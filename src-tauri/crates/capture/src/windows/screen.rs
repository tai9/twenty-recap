//! One screen through Windows.Graphics.Capture.
use super::{Com, Shared, displays, explain};
use crate::shared::picture::{Picture, fit};
use crate::shared::session::{FRAMES_PER_SECOND, Latest, Message};
use anyhow::{Context, Result, bail};
use recap_lang::{tr, trf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, sync_channel};
use std::time::{Duration, Instant};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{Interface, factory};

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
/// One is held here until it is converted; the others let Windows deliver the next ones.
const BUFFERS: i32 = 3;
const PERIOD: Duration = Duration::from_millis((1000.0 / FRAMES_PER_SECOND) as u64);

/// Reports the size of the video once the first picture is there. After that, problems are retried for a few seconds
/// (a driver restart, a resolution change) before the recording ends.
pub fn run(display: Option<u32>, shared: &Shared, latest: &Latest, inbox: &Sender<Message>, ready: Sender<Result<(usize, usize)>>) {
    let opened = Com::new().and_then(|com| {
        let monitor = displays::find(display).context(tr!("The selected screen was not found. Choose a screen again.", "Không tìm thấy màn hình đã chọn. Hãy chọn lại màn hình."))?;
        let screen = Screen::open(&monitor, shared)?;
        Ok((com, monitor.id, screen))
    });
    let (_com, id, screen) = match opened {
        Ok(opened) => opened,
        Err(e) => { let _ = ready.send(Err(e)); return }
    };
    let size = fit(screen.size.Width as usize, screen.size.Height as usize, 1920);
    let mut screen = Some(screen);
    let mut ready = Some(ready);
    let begun = Instant::now();
    // On the recording clock: after sleep, the screen gets its full time to come back.
    let mut lost: Option<f64> = None;
    let mut reopened = 0;
    let mut last_error = String::new();
    while !shared.stopped() {
        let result = match &mut screen {
            Some(open) => open.follow(size, latest, id),
            None => displays::find(Some(id)).context(tr!("The screen being recorded was disconnected.", "Màn hình đang ghi đã bị ngắt kết nối.")).and_then(|monitor| {
                let open = Screen::open(&monitor, shared)?;
                // It could go on for the whole meeting.
                reopened += 1;
                if reopened <= 20 { shared.log.line("screen: opened again") }
                screen = Some(open);
                lost = None;
                Ok(false)
            }),
        };
        match result {
            Ok(new_picture) => {
                // A screen that is off sends nothing; the video then starts black.
                if (new_picture || begun.elapsed() > Duration::from_secs(3)) && let Some(ready) = ready.take() {
                    let _ = ready.send(Ok(size));
                }
            }
            Err(e) => {
                let text = format!("{e:#}");
                if text != last_error { shared.log.line(format!("screen: {text}")) }
                last_error = text;
                screen = None;
                let now = shared.clock.now();
                if now - *lost.get_or_insert(now) > 5.0 {
                    match ready.take() {
                        Some(ready) => { let _ = ready.send(Err(e)); }
                        None => { let _ = inbox.send(Message::Interrupt(last_error, shared.clock.now())); }
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        }
    }
}

struct Screen {
    context: ID3D11DeviceContext,
    device: ID3D11Device,
    winrt_device: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// Of the pictures in the pool.
    size: SizeInt32,
    arrived: Receiver<()>,
    closed: Arc<AtomicBool>,
    /// The newest one not converted yet.
    held: Option<Direct3D11CaptureFrame>,
    converted: Instant,
    looked: Instant,
    /// Memory the processor can read, reused while the size stays the same.
    readable: Option<(ID3D11Texture2D, u32, u32)>,
}

impl Screen {
    fn open(monitor: &displays::Monitor, shared: &Shared) -> Result<Screen> {
        let fail = |step: &'static str| move |e| explain(&trf!("Could not record the screen ({step})", "Không ghi được màn hình ({step})"), e);
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            bail!(tr!("This version of Windows cannot record the screen. Windows 10 2004 or later is required.", "Bản Windows này không ghi được màn hình. Cần Windows 10 2004 trở lên."));
        }
        let (mut device, mut context) = (None, None);
        let create = |kind, device: &mut Option<ID3D11Device>, context: &mut Option<ID3D11DeviceContext>| unsafe {
            D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(device), None, Some(context))
        };
        if let Err(e) = create(D3D_DRIVER_TYPE_HARDWARE, &mut device, &mut context) {
            shared.log.line(format!("no graphics card, using software: {e}"));
            create(D3D_DRIVER_TYPE_WARP, &mut device, &mut context).map_err(fail("Direct3D"))?;
        }
        let (device, context) = device.zip(context).context(tr!("Could not record the screen (Direct3D)", "Không ghi được màn hình (Direct3D)"))?;
        let dxgi: IDXGIDevice = device.cast().map_err(fail("DXGI"))?;
        let winrt_device: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }.and_then(|d| d.cast()).map_err(fail("DXGI"))?;

        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(fail("interop"))?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor.handle) }.map_err(fail(tr!("display", "màn hình")))?;
        let size = item.Size().map_err(fail(tr!("size", "kích thước")))?;
        if size.Width < 2 || size.Height < 2 {
            bail!(trf!("Could not record the screen (size {}x{}).", "Không ghi được màn hình (kích thước {}x{}).", size.Width, size.Height));
        }
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt_device, FORMAT, BUFFERS, size).map_err(fail(tr!("buffer", "bộ đệm")))?;
        // Windows calls these on its own threads. They only leave a note; all the work happens on this thread.
        let (note, arrived) = sync_channel(1);
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = note.try_send(());
            Ok(())
        }))
        .map_err(fail(tr!("events", "sự kiện")))?;
        let closed = Arc::new(AtomicBool::new(false));
        let flag = closed.clone();
        item.Closed(&TypedEventHandler::new(move |_, _| {
            flag.store(true, Ordering::SeqCst);
            Ok(())
        }))
        .map_err(fail(tr!("events", "sự kiện")))?;
        let session = pool.CreateCaptureSession(&item).map_err(fail(tr!("session", "phiên ghi")))?;
        // Neither exists on every Windows version, and the recording works without them.
        if let Err(e) = session.SetIsCursorCaptureEnabled(true) { shared.log.line(format!("cursor: {e}")) }
        if let Err(e) = hide_border(&session) { shared.log.line(format!("yellow border stays: {e}")) }
        session.StartCapture().map_err(fail(tr!("start", "bắt đầu")))?;
        shared.log.line(format!("screen: {}x{}", size.Width, size.Height));
        let long_ago = Instant::now().checked_sub(PERIOD).unwrap_or_else(Instant::now);
        Ok(Screen {
            context, device, winrt_device, pool, session, size, arrived, closed,
            held: None, converted: long_ago, looked: Instant::now(), readable: None,
        })
    }

    /// Runs for at most one period. True when there is a new picture in `latest`.
    fn follow(&mut self, target: (usize, usize), latest: &Latest, id: u32) -> Result<bool> {
        // Pictures come up to 60 times a second and must be taken at once: Windows drops new ones when the pool is
        // full, and the last change before a still screen would be lost.
        match self.arrived.recv_timeout(PERIOD.saturating_sub(self.converted.elapsed()).max(Duration::from_millis(5))) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => bail!(tr!("Windows stopped the screen recording.", "Windows đã dừng việc ghi màn hình.")),
        }
        // An error here means that there is none.
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(old) = self.held.replace(frame) { let _ = old.Close(); }
        }
        if self.closed.load(Ordering::SeqCst) {
            bail!(tr!("The screen being recorded was disconnected.", "Màn hình đang ghi đã bị ngắt kết nối."));
        }
        if self.looked.elapsed() > Duration::from_secs(1) {
            self.looked = Instant::now();
            // Windows does not always report a disconnected screen.
            displays::find(Some(id)).context(tr!("The screen being recorded was disconnected.", "Màn hình đang ghi đã bị ngắt kết nối."))?;
        }
        if self.converted.elapsed() < PERIOD {
            return Ok(false);
        }
        let Some(frame) = self.held.take() else {
            // Nothing changed. Wait a whole period again.
            self.converted = Instant::now();
            return Ok(false);
        };
        self.converted = Instant::now();
        let fail = |e| explain(tr!("Could not read the picture from the screen", "Không đọc được hình từ màn hình"), e);
        let content = frame.ContentSize().map_err(fail)?;
        let picture = self.read(&frame, content, target);
        let _ = frame.Close();
        *latest.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(picture?));
        if content != self.size && content.Width > 0 && content.Height > 0 {
            // The resolution changed.
            self.pool.Recreate(&self.winrt_device, FORMAT, BUFFERS, content).map_err(fail)?;
            self.size = content;
        }
        Ok(true)
    }

    fn read(&mut self, frame: &Direct3D11CaptureFrame, content: SizeInt32, target: (usize, usize)) -> Result<Picture> {
        let fail = |e| explain(tr!("Could not read the picture from the screen", "Không đọc được hình từ màn hình"), e);
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface().and_then(|s| s.cast()).map_err(fail)?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }.map_err(fail)?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut desc) };
        let (width, height) = (desc.Width, desc.Height);
        if self.readable.as_ref().is_none_or(|r| (r.1, r.2) != (width, height)) {
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            desc.MiscFlags = 0;
            let mut copy = None;
            unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut copy)) }.map_err(fail)?;
            self.readable = copy.map(|c| (c, width, height));
        }
        let (copy, ..) = self.readable.as_ref().context(tr!("Could not read the picture from the screen", "Không đọc được hình từ màn hình"))?;
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.context.CopyResource(copy, &texture);
            self.context.Map(copy, 0, D3D11_MAP_READ, 0, Some(&mut map)).map_err(fail)?;
        }
        // The picture can be smaller than its buffer right after a resolution change.
        let seen = (content.Width.clamp(1, width as i32) as usize, content.Height.clamp(1, height as i32) as usize);
        let stride = map.RowPitch as usize;
        // The last row may end without padding.
        let pixels = unsafe { std::slice::from_raw_parts(map.pData as *const u8, stride * (height as usize - 1) + width as usize * 4) };
        let picture = Picture::from_bgra(pixels, stride, seen, target);
        unsafe { self.context.Unmap(copy, 0) };
        Ok(picture)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        if let Some(frame) = self.held.take() { let _ = frame.Close(); }
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

/// Windows 11 only.
fn hide_border(session: &GraphicsCaptureSession) -> windows::core::Result<()> {
    // Asking is required, but apps outside the Store get no prompt. A missing answer must not hold up the recording.
    if let Ok(request) = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless) {
        let limit = Instant::now() + Duration::from_secs(1);
        // 0: still running.
        while request.Status()?.0 == 0 && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    session.SetIsBorderRequired(false)
}
