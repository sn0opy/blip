# Changelog

## 0.10.0

### Fixes

- Show every image while holding a navigation key

### Performance

- Render previews on the GPU

## 0.9.1

### Fixes

- Read uncompressed XISF subblocks

## 0.9.0

### Features

- Read file headers without loading image data
- Add filter and flat view to file list
- Add header search to file list filter
- Reject files and move, trash or delete them together
- Scroll the shortcuts dialog in short windows
- Add option to enable star alignment

### Fixes

- Keep files when Enter presses a focused Cancel button
- Evict images outside the prefetch window first and drop the old folder's texture
- Trim XISF property values when shown
- Keep the shown image when a hidden selection is removed
- Open relative paths given on the command line

### Performance

- Build overlays and the header table order only when they change
- Handle rejected files in the background

## 0.8.0

### Features

- Add optional toolbar for touch screens

## 0.7.0

### Features

- Add option to show a file's headers

## 0.6.1

### Fixes

- Default to DX12 as backend on Windows to prevent crashes
- Prevent file tree from jumping around on selection
- Allow the settings dialog to scroll

## 0.6.0

### Features

- Add permanent settings
- Add option to zoom image to 1:1
- Add option for recursive search
- Improve performance for clipping, binning and stretching
- Prefetch more full res images if memory allows it
- Don't block UI while listing folders
- Reduce plate solve clutter in info panel
- Add file tree context menu

### Fixes

- Set maximum image preview size dynamically
- Reject compressed XISF blocks that can't hold their claimed size
- Render float FITS images with slightly out-of-range samples

## 0.5.0

### Features

- Plate solve against an embedded star catalog (demo)
- Add option to boost the stretch

### Fixes

- Bump blip-core dependency for web
- Keep refined star centroids inside the image

## 0.4.0

### Features

- Show worker, queue and timing details in the debug overlay
- Add experimental WebAssembly build
- Display blip version in help dialog
- Make file list scroll horizontally
- Add option to display sensor tilt
- Add aberration inspection

### Fixes

- Reject XISF images too large to allocate
- Apply prettier formatting

## 0.3.1

### Fixes

- Disable redraws on Windows while dragging the window

## 0.3.0

### Features

- Associate FITS files with blip on all platforms
- Implement rendering for .xisf files
- Improve startup time by loading image while window renders
- Improve time to show first image
- Add option to toggle auto stretch

## 0.2.1

### Fixes

- Properly name release packages

## 0.2.0

### Features

- Add nix flake
- Add more shortcuts + improve release packaging

### Fixes

- Build release flatpaks on ubuntu 24.04

## 0.1.0

### Features

- Initial commit
