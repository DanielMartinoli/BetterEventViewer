//! A small single-threaded async runtime on top of the UI thread's DispatcherQueue, plus the
//! glue XAML needs from Rust: a `Send` wrapper for UI-thread state, background work, timers
//! and value boxing.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::ThreadId;
use std::time::Duration;

use windows_core::{HSTRING, IInspectable, Interface};
use windows_reference::IReference;
use winui3::Microsoft::UI::Dispatching::{DispatcherQueue, DispatcherQueueHandler};

// ---------------------------------------------------------------------------------------------
// UI-thread values inside `Send` closures
// ---------------------------------------------------------------------------------------------

/// Lets a UI-thread value ride in a closure that WinRT requires to be `Send`. Every XAML event
/// is raised on the UI thread, so the value is only ever touched there; `get` checks that, and a
/// value dropped on another thread is leaked rather than released off-thread.
pub struct Local<T> {
    value: std::mem::ManuallyDrop<T>,
    thread: ThreadId,
}

unsafe impl<T> Send for Local<T> {}
unsafe impl<T> Sync for Local<T> {}

impl<T> Local<T> {
    pub fn new(value: T) -> Self {
        Local { value: std::mem::ManuallyDrop::new(value), thread: std::thread::current().id() }
    }
    pub fn get(&self) -> &T {
        assert_eq!(self.thread, std::thread::current().id(), "UI value used off the UI thread");
        &self.value
    }
}

impl<T> Drop for Local<T> {
    fn drop(&mut self) {
        if self.thread == std::thread::current().id() {
            unsafe { std::mem::ManuallyDrop::drop(&mut self.value) };
        }
    }
}

/// Keeps an event subscription for the life of the element. (Dropping the revoker that an
/// event registration returns unsubscribes the handler.)
pub fn keep(r: windows_core::Result<windows_core::EventRevoker>) {
    if let Ok(r) = r {
        r.forget();
    }
}

// ---------------------------------------------------------------------------------------------
// Executor
// ---------------------------------------------------------------------------------------------

type Task = Pin<Box<dyn Future<Output = ()>>>;

thread_local! {
    static TASKS: RefCell<HashMap<u64, Task>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static QUEUE: RefCell<Option<DispatcherQueue>> = const { RefCell::new(None) };
}

/// Must be called once on the UI thread before anything is spawned.
pub fn init() {
    let queue = DispatcherQueue::GetForCurrentThread().expect("no DispatcherQueue on this thread");
    QUEUE.with(|q| *q.borrow_mut() = Some(queue));
}

fn queue() -> DispatcherQueue {
    QUEUE.with(|q| q.borrow().clone().expect("rt::init not called"))
}

struct TaskWaker {
    id: u64,
    // DispatcherQueue is agile, so any thread may use it to post the wake-up.
    raw: AgileQueue,
}

#[derive(Clone)]
struct AgileQueue(DispatcherQueue);
unsafe impl Send for AgileQueue {}
unsafe impl Sync for AgileQueue {}

impl Wake for TaskWaker {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }
    fn wake_by_ref(self: &Arc<Self>) {
        let id = self.id;
        let _ = self.raw.0.TryEnqueue(&DispatcherQueueHandler::new(move || {
            poll_task(id);
            Ok(())
        }));
    }
}

/// Runs a future on the UI thread. It starts immediately and continues whenever it is woken.
pub fn spawn(future: impl Future<Output = ()> + 'static) {
    let id = NEXT.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    });
    TASKS.with(|t| t.borrow_mut().insert(id, Box::pin(future)));
    poll_task(id);
}

fn poll_task(id: u64) {
    // Take the task out while polling: polling may run XAML code that spawns or wakes tasks.
    let Some(mut task) = TASKS.with(|t| t.borrow_mut().remove(&id)) else { return };
    let q = queue();
    let waker = Waker::from(Arc::new(TaskWaker { id, raw: AgileQueue(q) }));
    let mut cx = Context::from_waker(&waker);
    if task.as_mut().poll(&mut cx).is_pending() {
        TASKS.with(|t| t.borrow_mut().insert(id, task));
    }
}

/// Posts work to the UI thread from any thread.
#[derive(Clone)]
pub struct Poster(AgileQueue);

pub fn poster() -> Poster {
    Poster(AgileQueue(queue()))
}

impl Poster {
    pub fn post(&self, f: impl FnOnce() + Send + 'static) {
        let f = Mutex::new(Some(f));
        let _ = self.0.0.TryEnqueue(&DispatcherQueueHandler::new(move || {
            if let Some(f) = f.lock().unwrap().take() {
                f();
            }
            Ok(())
        }));
    }

    /// Like `post`, behind input and rendering: for bulk updates (formatted messages).
    pub fn post_low(&self, f: impl FnOnce() + Send + 'static) {
        use winui3::Microsoft::UI::Dispatching::DispatcherQueuePriority;
        let f = Mutex::new(Some(f));
        let _ = self.0.0.TryEnqueueWithPriority(
            DispatcherQueuePriority::Low,
            &DispatcherQueueHandler::new(move || {
                if let Some(f) = f.lock().unwrap().take() {
                    f();
                }
                Ok(())
            }),
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Background work
// ---------------------------------------------------------------------------------------------

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

/// The result of work running on another thread.
pub struct Join<T> {
    slot: Arc<Mutex<Slot<T>>>,
}

impl<T> Join<T> {
    fn new() -> (Self, Arc<Mutex<Slot<T>>>) {
        let slot = Arc::new(Mutex::new(Slot { value: None, waker: None }));
        (Join { slot: slot.clone() }, slot)
    }
}

fn complete<T>(slot: &Mutex<Slot<T>>, value: T) {
    let waker = {
        let mut s = slot.lock().unwrap();
        s.value = Some(value);
        s.waker.take()
    };
    if let Some(w) = waker {
        w.wake();
    }
}

impl<T> Future for Join<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut s = self.slot.lock().unwrap();
        match s.value.take() {
            Some(v) => Poll::Ready(v),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// Runs `f` on a new background thread.
pub fn background<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Join<T> {
    let (join, slot) = Join::new();
    std::thread::spawn(move || complete(&slot, f()));
    join
}

/// Runs `f` on a new single-threaded-apartment thread: for classic Win32 dialogs (file pickers,
/// the security editor, Select Computer), which run their own modal loop and must not be nested
/// inside a XAML event handler.
pub fn sta<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Join<T> {
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    let (join, slot) = Join::new();
    std::thread::Builder::new()
        .name("System dialog".into())
        .spawn(move || {
            unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
            let r = f();
            unsafe { CoUninitialize() };
            complete(&slot, r);
        })
        .expect("cannot start dialog thread");
    join
}

pub fn sleep(d: Duration) -> Join<()> {
    background(move || std::thread::sleep(d))
}

pub enum Either<A, B> {
    Left(A),
    Right(B),
}

/// Waits for whichever of two futures finishes first.
pub async fn race<A: Future, B: Future>(a: A, b: B) -> Either<A::Output, B::Output> {
    let mut a = std::pin::pin!(a);
    let mut b = std::pin::pin!(b);
    std::future::poll_fn(|cx| {
        if let Poll::Ready(v) = a.as_mut().poll(cx) {
            return Poll::Ready(Either::Left(v));
        }
        if let Poll::Ready(v) = b.as_mut().poll(cx) {
            return Poll::Ready(Either::Right(v));
        }
        Poll::Pending
    })
    .await
}

// ---------------------------------------------------------------------------------------------
// Boxing values for XAML
// ---------------------------------------------------------------------------------------------

pub fn bstr(s: &str) -> IInspectable {
    IReference::<HSTRING>::from(s).into()
}

pub fn bbox<T: windows_core::RuntimeType + 'static>(v: T) -> IInspectable
where
    IReference<T>: From<T>,
{
    IReference::<T>::from(v).into()
}

pub fn unbox_bool(v: &IInspectable) -> Option<bool> {
    v.cast::<IReference<bool>>().and_then(|r| r.Value()).ok()
}

pub fn unbox_i64(v: &IInspectable) -> Option<i64> {
    v.cast::<IReference<i64>>().and_then(|r| r.Value()).ok()
}

// ---------------------------------------------------------------------------------------------
// Interfaces the projection lacks
// ---------------------------------------------------------------------------------------------

/// The vtable of a WinRT interface known only by its IID (`define_interface!`): its methods
/// are called by slot, with the IID and slots from the metadata (`tools/winmd-interface.ps1`).
#[repr(C)]
pub struct Slots {
    base: windows_core::IInspectable_Vtbl,
}

/// The function in slot `index` of a COM or WinRT object's vtable (IUnknown 0-2, IInspectable
/// 3-5, then the interface's methods in order), to be transmuted to its signature.
///
/// # Safety
/// `this` must be a live interface pointer whose vtable has more than `index` slots.
pub unsafe fn slot(this: *mut std::ffi::c_void, index: usize) -> *const std::ffi::c_void {
    unsafe { *(*(this as *const *const *const std::ffi::c_void)).add(index) }
}
