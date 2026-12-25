//! Previews rendered from the raw samples by compute shaders.

use super::texture::{OutOfMemory, mip_count, out_of_memory, scope_error};
use blip_core::image::Image;
use blip_core::plan::PreviewPlan;
use eframe::wgpu::{self, util::DeviceExt};

/// As in the shaders.
const WORKGROUP: u32 = 8;
/// Larger blocks could overflow the shader's sums.
const MAX_BIN: usize = 256;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    src_width: u32,
    src_height: u32,
    width: u32,
    height: u32,
    bin: u32,
    planes: u32,
    bayer: u32,
    _padding: u32,
    cell: [u32; 4],
}

pub struct Rendered {
    pub texture: wgpu::Texture,
    pub commands: wgpu::CommandBuffer,
}

pub struct PreviewRenderer {
    device: wgpu::Device,
    preview: wgpu::ComputePipeline,
    mip: wgpu::ComputePipeline,
}

impl PreviewRenderer {
    pub fn new(device: &wgpu::Device) -> Option<Self> {
        let limits = device.limits();
        if limits.max_compute_invocations_per_workgroup < WORKGROUP * WORKGROUP
            || limits.max_storage_buffers_per_shader_stage < 2
            || limits.max_storage_textures_per_shader_stage < 1
        {
            return None;
        }
        let scope = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = |label, source| {
            let module = device.create_shader_module(source);
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        let renderer = Self {
            preview: pipeline("preview", wgpu::include_wgsl!("preview.wgsl")),
            mip: pipeline("mip", wgpu::include_wgsl!("mip.wgsl")),
            device: device.clone(),
        };
        if let Some(e) = scope_error(validation).or(scope_error(scope)) {
            eprintln!("rendering previews on the CPU: {e}");
            return None;
        }
        Some(renderer)
    }

    pub fn supports(&self, img: &Image, plan: &PreviewPlan) -> bool {
        let limits = self.device.limits();
        let bytes = sample_bytes(img);
        plan.bin <= MAX_BIN
            && bytes <= limits.max_storage_buffer_binding_size
            && bytes <= limits.max_buffer_size
    }

    pub fn render(
        &self,
        name: &str,
        img: &Image,
        plan: &PreviewPlan,
    ) -> Result<Rendered, OutOfMemory> {
        let samples = self.upload_samples(img)?;
        let texture = self.create_texture(name, plan)?;
        let init = |label, usage, contents: &[u8]| {
            (self.device).create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let params = init(
            "preview params",
            wgpu::BufferUsages::UNIFORM,
            bytemuck::bytes_of(&params(img, plan)),
        );
        let stretch = init(
            "preview stretch",
            wgpu::BufferUsages::STORAGE,
            bytemuck::cast_slice(&packed_luts(&plan.luts)),
        );

        let levels: Vec<_> = (0..texture.mip_level_count())
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let mut encoder = (self.device).create_command_encoder(&Default::default());
        let mut pass = encoder.begin_compute_pass(&Default::default());
        let resources = [
            params.as_entire_binding(),
            samples.as_entire_binding(),
            stretch.as_entire_binding(),
            wgpu::BindingResource::TextureView(&levels[0]),
        ];
        self.dispatch(&mut pass, &self.preview, resources, texture.size());
        for (level, pair) in levels.windows(2).enumerate() {
            let resources = [&pair[0], &pair[1]].map(wgpu::BindingResource::TextureView);
            let size = texture
                .size()
                .mip_level_size(level as u32 + 1, wgpu::TextureDimension::D2);
            self.dispatch(&mut pass, &self.mip, resources, size);
        }
        drop(pass);
        Ok(Rendered {
            texture,
            commands: encoder.finish(),
        })
    }

    fn dispatch<const N: usize>(
        &self,
        pass: &mut wgpu::ComputePass,
        pipeline: &wgpu::ComputePipeline,
        resources: [wgpu::BindingResource; N],
        size: wgpu::Extent3d,
    ) {
        let mut binding = 0;
        let entries = resources.map(|resource| {
            binding += 1;
            wgpu::BindGroupEntry {
                binding: binding - 1,
                resource,
            }
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        let groups = |side: u32| side.div_ceil(WORKGROUP);
        pass.dispatch_workgroups(groups(size.width), groups(size.height), 1);
    }

    fn upload_samples(&self, img: &Image) -> Result<wgpu::Buffer, OutOfMemory> {
        let scope = (self.device).push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("raw samples"),
            size: sample_bytes(img),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: true,
        });
        if out_of_memory(scope) {
            return Err(OutOfMemory);
        }
        let bytes: &[u8] = bytemuck::cast_slice(&img.data);
        (buffer.get_mapped_range_mut(..))
            .map_err(|_| OutOfMemory)?
            .slice(..bytes.len())
            .copy_from_slice(bytes);
        buffer.unmap();
        Ok(buffer)
    }

    fn create_texture(&self, name: &str, plan: &PreviewPlan) -> Result<wgpu::Texture, OutOfMemory> {
        let scope = (self.device).push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(name),
            size: wgpu::Extent3d {
                width: plan.width as u32,
                height: plan.height as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_count(plan.width, plan.height),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        if out_of_memory(scope) {
            return Err(OutOfMemory);
        }
        Ok(texture)
    }
}

fn sample_bytes(img: &Image) -> u64 {
    (size_of_val(&img.data[..]) as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT)
}

fn params(img: &Image, plan: &PreviewPlan) -> Params {
    let cell = [(0, 0), (1, 0), (0, 1), (1, 1)];
    Params {
        src_width: img.width as u32,
        src_height: img.height as u32,
        width: plan.width as u32,
        height: plan.height as u32,
        bin: plan.bin as u32,
        planes: img.planes as u32,
        bayer: img.bayer.is_some().into(),
        _padding: 0,
        cell: cell.map(|(x, y)| img.bayer.map_or(0, |b| b.channel(x, y) as u32)),
    }
}

fn packed_luts(luts: &[Vec<u8>]) -> Vec<u32> {
    let lut = |channel: usize| luts.get(channel).unwrap_or(&luts[0]);
    (lut(0).iter().zip(lut(1)).zip(lut(2)))
        .map(|((&r, &g), &b)| u32::from_le_bytes([r, g, b, 0]))
        .collect()
}

#[cfg(test)]
mod tests;
