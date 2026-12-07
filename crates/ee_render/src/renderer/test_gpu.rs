//! The pass tests' device: wgpu's fallback adapter (WARP on Windows, llvmpipe on Linux) when there is one, else the
//! test is skipped with a message. One device at a time (WARP faulted with devices made in parallel: gx/gpu.rs).

use std::sync::{Mutex, MutexGuard};

pub struct TestGpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    _guard: MutexGuard<'static, ()>,
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let waker = std::task::Waker::noop();
    let mut context = std::task::Context::from_waker(waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

/// The fallback adapter's device, or None (and a "skipped" line) where there is none.
pub fn fallback() -> Option<TestGpu> {
    static DEVICE: Mutex<()> = Mutex::new(());
    let guard = DEVICE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::default(),
        force_fallback_adapter: true,
        compatible_surface: None,
    }));
    let Ok(adapter) = adapter else {
        eprintln!("skipped: no fallback adapter (WARP, llvmpipe) on this machine");
        return None;
    };
    let device = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()));
    let Ok((device, queue)) = device else {
        eprintln!("skipped: the fallback adapter gave no device");
        return None;
    };
    Some(TestGpu { device, queue, _guard: guard })
}

/// A render target of the frame's kind: BGRA colour (and a depth texture).
pub fn target(gpu: &TestGpu, size: (u32, u32)) -> (wgpu::Texture, wgpu::Texture) {
    let texture = |format, usage| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let color = texture(
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
    );
    let depth = texture(super::targets::DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
    (color, depth)
}

/// The texture filled with one BGRA colour.
pub fn fill(gpu: &TestGpu, texture: &wgpu::Texture, bgra: [u8; 4]) {
    let (w, h) = (texture.width(), texture.height());
    let data: Vec<u8> = (0..w * h).flat_map(|_| bgra).collect();
    gpu.queue.write_texture(
        texture.as_image_copy(),
        &data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
}
