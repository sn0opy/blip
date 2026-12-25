use super::super::texture::{Level, block_on, smooth_mips};
use super::*;
use blip_core::image::parse;
use blip_core::process::{Rgba8, StretchParams, clip_stats, render_preview};
use std::collections::HashSet;

/// One per backend and GPU, as each backend has its own shader compiler.
fn renderers() -> Vec<(String, PreviewRenderer, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let backends = wgpu::Backends::PRIMARY;
    let mut names = HashSet::new();
    (block_on(instance.enumerate_adapters(backends)).into_iter())
        .filter_map(|adapter| {
            let info = adapter.get_info();
            let name = format!("{:?} {}", info.backend, info.name);
            if !names.insert(name.clone()) {
                return None;
            }
            let (device, queue) = block_on(adapter.request_device(&Default::default())).ok()?;
            let renderer = PreviewRenderer::new(&device).expect(&name);
            Some((name, renderer, queue))
        })
        .collect()
}

fn image(w: usize, h: usize, planes: usize, bayer: Option<&str>) -> Image {
    let mut cards = vec![
        "SIMPLE  = T".to_string(),
        "BITPIX  = 16".into(),
        format!("NAXIS   = {}", if planes == 1 { 2 } else { 3 }),
        format!("NAXIS1  = {w}"),
        format!("NAXIS2  = {h}"),
    ];
    if planes > 1 {
        cards.push(format!("NAXIS3  = {planes}"));
    }
    cards.extend(["BZERO   = 32768".into(), "BSCALE  = 1".into()]);
    cards.extend(bayer.map(|b| format!("BAYERPAT= '{b}'")));
    cards.push("END".into());
    let mut file: Vec<u8> = (cards.iter())
        .flat_map(|c| format!("{c:<80}").into_bytes())
        .collect();
    file.resize(file.len().next_multiple_of(2880), b' ');
    for i in 0..(w * h * planes) as u32 {
        let noise = (i.wrapping_mul(0x9E37_79B9) >> 16).wrapping_mul(0x2C1B_3C6D) >> 16;
        let v = 900 + noise % 500 + if noise % 41 == 0 { 40_000 } else { 0 };
        file.extend((v as u16 ^ 0x8000).to_be_bytes());
    }
    file.resize(file.len().next_multiple_of(2880), 0);
    parse(&file).unwrap()
}

fn read_level(device: &wgpu::Device, queue: &wgpu::Queue, t: &wgpu::Texture, mip: u32) -> Vec<u8> {
    let size = t.size().mip_level_size(mip, wgpu::TextureDimension::D2);
    let row = (4 * size.width).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * size.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            mip_level: mip,
            ..t.as_image_copy()
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let mapped = buffer.get_mapped_range(..).unwrap();
    (mapped.chunks(row as usize))
        .flat_map(|r| r[..4 * size.width as usize].to_vec())
        .collect()
}

#[test]
fn gpu_previews_match_the_cpu() {
    for (name, renderer, queue) in renderers() {
        eprintln!("testing {name}");
        compare_with_cpu(&name, &renderer, &queue);
    }
}

fn compare_with_cpu(gpu_name: &str, renderer: &PreviewRenderer, queue: &wgpu::Queue) {
    let params = StretchParams::default();
    for (w, h) in [(91, 60), (64, 47), (3, 3), (1, 5)] {
        for (planes, bayer) in [
            (1, None),
            (3, None),
            (1, Some("RGGB")),
            (1, Some("BGGR")),
            (1, Some("GRBG")),
            (1, Some("GBRG")),
        ] {
            let img = image(w, h, planes, bayer);
            for side in [None, Some(46), Some(20), Some(5)] {
                let case = format!("{gpu_name} {w}x{h}x{planes} {bayer:?} {side:?}");
                let plan = PreviewPlan::new(&img, side, params);
                assert!(renderer.supports(&img, &plan));
                let r = renderer.render("test", &img, &plan).unwrap();
                queue.submit([r.commands]);

                let (cpu, _) = render_preview::<Rgba8>(&img, &clip_stats(&img), side, params);
                let base = Level {
                    width: cpu.width,
                    height: cpu.height,
                    pixels: cpu.pixels,
                };
                let levels = smooth_mips(base);
                assert_eq!(levels.len() as u32, r.texture.mip_level_count(), "{case}");
                for (mip, level) in levels.iter().enumerate() {
                    let gpu = read_level(&renderer.device, queue, &r.texture, mip as u32);
                    let cpu: &[u8] = bytemuck::cast_slice(&level.pixels);
                    // Rounding differences may add up over the mip levels.
                    let worst = (gpu.iter().zip(cpu)).map(|(a, b)| a.abs_diff(*b)).max();
                    let allowed = if mip == 0 { 0 } else { 2 };
                    assert_eq!(gpu.len(), cpu.len(), "{case} mip {mip}");
                    assert!(worst <= Some(allowed), "{case} mip {mip}: {worst:?}");
                }
            }
        }
    }
}
