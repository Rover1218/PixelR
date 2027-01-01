// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Graphics devices: D3D11 on the low-power (integrated) GPU, Direct2D,
//! DirectWrite, and the Windows compositor with its D2D interop device.

use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Composition::{CompositionDrawingSurface, CompositionGraphicsDevice, Compositor};
use windows::Win32::Foundation::D2DERR_RECREATE_TARGET;
use windows::Win32::Graphics::Direct2D::{D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Device, ID2D1Factory1};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
};
use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    DXGI_ERROR_DRIVER_INTERNAL_ERROR, DXGI_GPU_PREFERENCE_MINIMUM_POWER, IDXGIAdapter1, IDXGIDevice, IDXGIFactory6,
};
use windows::Win32::System::WinRT::Composition::{ICompositionGraphicsDeviceInterop, ICompositorInterop};
use windows::core::{HRESULT, Interface, Result};

pub struct RenderDevice {
    d2d_factory: ID2D1Factory1,
    pub d2d: ID2D1Device,
    /// What Direct2D draws goes through this one.
    d3d: ID3D11DeviceContext,
    pub dwrite: IDWriteFactory,
    pub compositor: Compositor,
    graphics: CompositionGraphicsDevice,
}

/// The graphics card's; or, when its driver is stuck or gone, Windows' own that
/// only takes the processor: a window that can't be drawn helps nobody.
fn create_d3d() -> Result<ID3D11Device> {
    by_card().or_else(|e| {
        crate::log::debug(&format!("drawing without the graphics card: {e}"));
        by_processor()
    })
}

fn by_processor() -> Result<ID3D11Device> {
    let mut d3d = None;
    unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)? };
    d3d.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))
}

fn by_card() -> Result<ID3D11Device> {
    unsafe {
        // Integrated GPU first, so a second, stronger one can stay asleep.
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
        let adapter: IDXGIAdapter1 = factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER)?;
        let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0];
        let mut d3d = None;
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            Default::default(),
            // Intel's driver otherwise keeps pictures and lists for threads of its
            // own: twice the memory, and a window like ours isn't drawn any faster.
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            None,
            None,
        )?;
        d3d.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))
    }
}

fn create_d2d(factory: &ID2D1Factory1) -> Result<(ID2D1Device, ID3D11DeviceContext)> {
    let d3d = create_d3d()?;
    unsafe { Ok((factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?, d3d.GetImmediateContext()?)) }
}

impl RenderDevice {
    /// Needs a DispatcherQueue on the current thread (created in `main`).
    pub fn new() -> Result<Self> {
        unsafe {
            let d2d_factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let (d2d, d3d) = create_d2d(&d2d_factory)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let compositor = Compositor::new()?;
            let interop: ICompositorInterop = compositor.cast()?;
            let graphics = interop.CreateGraphicsDevice(&d2d)?;
            Ok(Self { d2d_factory, d2d, d3d, dwrite, compositor, graphics })
        }
    }

    /// Goes on with a new device after the old one was lost. Bitmaps and
    /// surfaces made before are dead.
    pub fn renew(&mut self) -> Result<()> {
        let (d2d, d3d) = create_d2d(&self.d2d_factory)?;
        unsafe { self.graphics.cast::<ICompositionGraphicsDeviceInterop>()?.SetRenderingDevice(&d2d)? };
        (self.d2d, self.d3d) = (d2d, d3d);
        Ok(())
    }

    /// Has the card draw now what was drawn: until then the driver keeps all of
    /// it, and a window that is drawn once a second would never fill what it waits for.
    pub fn send_off(&self) {
        unsafe { self.d3d.Flush() }
    }

    /// What was needed to draw something seen through goes: as large as the window,
    /// and on integrated graphics that is ordinary memory. It comes back by itself.
    pub fn let_go(&self) {
        const NOT_USED_FOR_MS: u32 = 1000;
        unsafe { self.d2d.ClearResources(NOT_USED_FOR_MS) }
        self.send_off();
    }

    /// A premultiplied BGRA surface for D2D drawing, in physical pixels.
    pub fn create_surface(&self, w: f32, h: f32) -> Result<CompositionDrawingSurface> {
        self.graphics.CreateDrawingSurface(
            windows::Foundation::Size { Width: w.max(1.0), Height: h.max(1.0) },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )
    }
}

/// Whether an error means the device is gone (the driver restarted or was
/// updated, the GPU was unplugged), not that one drawing failed.
pub fn is_loss(code: HRESULT) -> bool {
    [DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DRIVER_INTERNAL_ERROR, D2DERR_RECREATE_TARGET].contains(&code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG};

    #[test]
    fn it_draws_without_a_graphics_card_too() {
        let factory: ID2D1Factory1 = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.unwrap();
        let dxgi: IDXGIDevice = by_processor().unwrap().cast().unwrap();
        assert!(unsafe { factory.CreateDevice(&dxgi) }.is_ok());
    }

    #[test]
    fn the_driver_gets_no_threads_of_its_own() {
        use windows::Win32::Graphics::Direct3D11::{D3D11_CREATE_DEVICE_FLAG, D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS};
        // Without a graphics card there is no driver either.
        if let Ok(d3d) = by_card() {
            let how = D3D11_CREATE_DEVICE_FLAG(unsafe { d3d.GetCreationFlags() } as _);
            assert!(how.contains(D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS));
        }
    }

    #[test]
    fn only_a_lost_device_counts_as_lost() {
        assert!(is_loss(HRESULT(0x887A0005_u32 as i32)), "removed");
        assert!(is_loss(HRESULT(0x887A0007_u32 as i32)), "reset");
        assert!(is_loss(HRESULT(0x8899000C_u32 as i32)), "Direct2D asks for a new target");
        assert!(!is_loss(E_FAIL));
        assert!(!is_loss(E_INVALIDARG));
    }
}
