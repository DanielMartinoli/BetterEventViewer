//! The on-device language model of the Windows AI APIs (`Microsoft.Windows.AI.Text`, in the
//! Windows App SDK's AI component), for AI insights: whether this computer has one the app may
//! use, and having it write an answer.
//!
//! The model runs on this computer (an NPU, or a recent graphics card); nothing is sent
//! anywhere. The app needs its package identity and the `systemAIModels` capability to be
//! answered at all, so a build run from `target` is refused. The app keeps no question and no
//! answer. Its log (which is for what went wrong) records only why there was no answer, or why
//! Windows wouldn't say whether it has the model: never a question or an answer.
//!
//! The projection has none of these types: the interfaces are declared by hand, with the IIDs
//! and slots of the AI component's metadata (`tools\winmd-interface.ps1 <name> -Winmd …`; a
//! test checks them against the metadata in the NuGet cache). Asynchronous operations are
//! waited for through `IAsyncInfo`, and their results read by slot.

// (The download, the refusal sentences and `offered` are for the card of Summarise and Explain,
// step 4 of docs/specs/ai-insights.md, which removes this.)
#![expect(dead_code, reason = "used by the AI insights card, still to be built")]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Foundation::IClosable;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows_core::{HRESULT, HSTRING, IInspectable, IUnknown, Interface, RuntimeName, implement, interface};
use windows_future::{AsyncStatus, IAsyncInfo};

use crate::rt::{Slots, slot};

windows_core::imp::define_interface!(ILanguageModelStatics, Slots, 0x8f18f9af_6095_553b_8d9d_6bcc98026546);
windows_core::imp::define_interface!(ILanguageModel2, Slots, 0x653b714e_f9b3_51cb_954f_5ea58f63ab89);
windows_core::imp::define_interface!(ILanguageModelOptions, Slots, 0x7f380003_5a09_5f1f_afb0_aa483e3670cc);
windows_core::imp::define_interface!(ILanguageModelResponseResult, Slots, 0x3a256fff_a426_5d3b_8e4b_3ac84162471e);
windows_core::imp::define_interface!(IAIFeatureReadyResult, Slots, 0x936a78a6_c242_5937_9814_e512d4193a6d);
windows_core::imp::define_interface!(IActivationFactory, Slots, 0x00000035_0000_0000_c000_000000000046);

/// The interfaces declared by hand, by name as the metadata has them, with their IIDs: what the
/// test against the metadata reads.
#[cfg(test)]
const DECLARED: &[(&str, windows_core::GUID)] = &[
    ("Microsoft.Windows.AI.Text.ILanguageModelStatics", ILanguageModelStatics::IID),
    ("Microsoft.Windows.AI.Text.ILanguageModel2", ILanguageModel2::IID),
    ("Microsoft.Windows.AI.Text.ILanguageModelOptions", ILanguageModelOptions::IID),
    ("Microsoft.Windows.AI.Text.ILanguageModelResponseResult", ILanguageModelResponseResult::IID),
    ("Microsoft.Windows.AI.IAIFeatureReadyResult", IAIFeatureReadyResult::IID),
];

struct LanguageModel;
impl RuntimeName for LanguageModel {
    const NAME: &'static str = "Microsoft.Windows.AI.Text.LanguageModel";
}
struct LanguageModelOptions;
impl RuntimeName for LanguageModelOptions {
    const NAME: &'static str = "Microsoft.Windows.AI.Text.LanguageModelOptions";
}

// The slots: 0-5 are IUnknown and IInspectable, then each interface's methods in the
// metadata's order. The test against the metadata checks each name.
// ILanguageModelStatics: [6] GetReadyState, [7] EnsureReadyAsync, [8] CreateAsync.
const GET_READY_STATE: usize = 6;
const ENSURE_READY_ASYNC: usize = 7;
const CREATE_ASYNC: usize = 8;
// ILanguageModel2: [7] GenerateResponseAsync(prompt, options), [14] GetUsablePromptLength(prompt).
const GENERATE_RESPONSE_ASYNC: usize = 7;
const GET_USABLE_PROMPT_LENGTH: usize = 14;
// ILanguageModelOptions: [7] put_Temperature, [11] put_TopK.
const PUT_TEMPERATURE: usize = 7;
const PUT_TOP_K: usize = 11;
// ILanguageModelResponseResult: [6] get_Text, [7] get_Status.
const GET_TEXT: usize = 6;
const GET_STATUS: usize = 7;
// IAIFeatureReadyResult: [8] get_ExtendedError, [9] get_Status.
const READY_EXTENDED_ERROR: usize = 8;
const READY_STATUS: usize = 9;
// IActivationFactory: [6] ActivateInstance.
const ACTIVATE_INSTANCE: usize = 6;
// IAsyncOperation<T>: [8] GetResults (after put_ and get_Completed). IAsyncOperationWithProgress<T, P>:
// [6] put_Progress, then get_Progress and the two of Completed before [10] GetResults.
const OPERATION_GET_RESULTS: usize = 8;
const PROGRESS_OPERATION_PUT_PROGRESS: usize = 6;
const PROGRESS_OPERATION_GET_RESULTS: usize = 10;

/// The metadata's slot names for the slots above, for the test.
#[cfg(test)]
const SLOTS: &[(&str, usize, &str)] = &[
    ("Microsoft.Windows.AI.Text.ILanguageModelStatics", GET_READY_STATE, "GetReadyState"),
    ("Microsoft.Windows.AI.Text.ILanguageModelStatics", ENSURE_READY_ASYNC, "EnsureReadyAsync"),
    ("Microsoft.Windows.AI.Text.ILanguageModelStatics", CREATE_ASYNC, "CreateAsync"),
    ("Microsoft.Windows.AI.Text.ILanguageModel2", GENERATE_RESPONSE_ASYNC, "GenerateResponseAsync(prompt, options)"),
    ("Microsoft.Windows.AI.Text.ILanguageModel2", GET_USABLE_PROMPT_LENGTH, "GetUsablePromptLength(prompt)"),
    ("Microsoft.Windows.AI.Text.ILanguageModelOptions", PUT_TEMPERATURE, "put_Temperature"),
    ("Microsoft.Windows.AI.Text.ILanguageModelOptions", PUT_TOP_K, "put_TopK"),
    ("Microsoft.Windows.AI.Text.ILanguageModelResponseResult", GET_TEXT, "get_Text"),
    ("Microsoft.Windows.AI.Text.ILanguageModelResponseResult", GET_STATUS, "get_Status"),
    ("Microsoft.Windows.AI.IAIFeatureReadyResult", READY_EXTENDED_ERROR, "get_ExtendedError"),
    ("Microsoft.Windows.AI.IAIFeatureReadyResult", READY_STATUS, "get_Status"),
];

/// How the model is asked: with little randomness, as Microsoft recommends for answers that
/// are consistent (they are still not repeatable).
const TEMPERATURE: f32 = 0.1;
const TOP_K: u32 = 1;

/// The longest answer taken, in characters. The instructions ask for a few sentences (the
/// longest good answer of the trial's rehearsal had 752); a model that goes on much longer is
/// repeating itself, and is stopped.
const MAX_ANSWER_CHARS: usize = 1500;

/// `AsyncOperationProgressHandler<LanguageModelResponseResult, String>`: called with each
/// piece of the answer as the model writes it. Its IID is made from this signature (a test
/// checks the two agree).
#[cfg(test)]
const PROGRESS_SIGNATURE: &str = "pinterface({55690902-0aab-421a-8778-f8ce5026d758};rc(Microsoft.Windows.AI.Text.LanguageModelResponseResult;{3a256fff-a426-5d3b-8e4b-3ac84162471e});string)";

#[interface("f4a5a68d-50cf-502d-84e5-f41c62830b58")]
unsafe trait IResponseProgress: IUnknown {
    /// `Invoke(asyncInfo, progressInfo)`: the operation, and the text written since the last call.
    unsafe fn invoke(&self, operation: *mut c_void, progress: *mut c_void) -> HRESULT;
}

/// The progress handler: adds each piece to the answer so far and hands that on, until the
/// answer runs on (`MAX_ANSWER_CHARS`), which it says in `ran_on`.
#[implement(IResponseProgress)]
struct Progress {
    text: Mutex<String>,
    ran_on: Arc<AtomicBool>,
    on_text: Box<dyn Fn(&str) + Send + Sync>,
}

impl IResponseProgress_Impl for Progress_Impl {
    unsafe fn invoke(&self, _operation: *mut c_void, progress: *mut c_void) -> HRESULT {
        // (An HSTRING passed in is borrowed: it is read, not released.)
        let piece: &HSTRING = unsafe { &*(&progress as *const *mut c_void as *const HSTRING) };
        let so_far = {
            let mut text = self.text.lock().unwrap();
            text.push_str(&piece.to_string_lossy());
            text.clone()
        };
        if runs_on(&so_far) {
            self.ran_on.store(true, Ordering::Relaxed);
        } else {
            (self.on_text)(&so_far);
        }
        HRESULT(0)
    }
}

/// `Microsoft.Windows.AI.AIFeatureReadyState` (the values of Microsoft.Windows.AI.winmd).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadyState {
    /// The model is on this computer and can be used.
    Ready,
    /// This computer can run the model, but Windows doesn't have it ready. That can mean it has
    /// yet to download it, but Windows also says it of a model that is there and answers. The
    /// app can't tell which, so it asks the person first (`Refusal::NeedsDownload`).
    NotReady,
    NotSupportedOnCurrentSystem,
    DisabledByUser,
    /// The package does not declare `systemAIModels`.
    CapabilityMissing,
    NotCompatibleWithSystemHardware,
    OsUpdateNeeded,
    /// A value this build does not know.
    Other(i32),
}

impl From<i32> for ReadyState {
    fn from(value: i32) -> ReadyState {
        match value {
            0 => ReadyState::Ready,
            1 => ReadyState::NotReady,
            2 => ReadyState::NotSupportedOnCurrentSystem,
            3 => ReadyState::DisabledByUser,
            4 => ReadyState::CapabilityMissing,
            5 => ReadyState::NotCompatibleWithSystemHardware,
            6 => ReadyState::OsUpdateNeeded,
            other => ReadyState::Other(other),
        }
    }
}

/// Why the app can't use the model, as Settings says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    /// The model is ready.
    Ready,
    /// The model can run here. Windows may have to download it first, when the person agrees.
    NotReadyYet,
    /// This computer can't run it (or needs a Windows update).
    NotSupported,
    OsUpdateNeeded,
    /// Turned off in Windows' settings, or by a policy.
    TurnedOff,
    /// A build run from `target`, which has no package identity.
    NotPackaged,
    /// Windows hasn't said yet, or would not say.
    Unknown,
}

/// Whether the language model can be used (`LanguageModel.GetReadyState`), or why Windows
/// would not say. It downloads nothing. Call it on a thread that has initialised WinRT.
pub fn language_model_state() -> Result<ReadyState, String> {
    let statics = windows_core::factory::<LanguageModel, ILanguageModelStatics>().map_err(|e| format!("no LanguageModel class: {e:?}"))?;
    type GetReadyState = unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT;
    let mut state = -1;
    let hr = unsafe {
        let f: GetReadyState = std::mem::transmute(slot(statics.as_raw(), GET_READY_STATE));
        f(statics.as_raw(), &mut state)
    };
    hr.ok().map_err(|e| format!("GetReadyState: {e:?}"))?;
    Ok(state.into())
}

/// What Windows said of the model at startup or since (`None` inside when it would not say;
/// unset while it is being asked).
static STATE: Mutex<Option<Option<ReadyState>>> = Mutex::new(None);

fn state() -> Option<Option<ReadyState>> {
    if let Some(fake) = fake() {
        let missing = fake == FAKE_DOWNLOAD && !FAKE_DOWNLOADED.load(Ordering::Relaxed);
        return Some(Some(if missing { ReadyState::NotReady } else { ReadyState::Ready }));
    }
    *STATE.lock().unwrap()
}

/// What the app can do with the model on this computer.
pub fn availability() -> Availability {
    if !crate::platform::is_packaged() && fake().is_none() {
        return Availability::NotPackaged;
    }
    match state() {
        Some(Some(ReadyState::Ready)) => Availability::Ready,
        Some(Some(ReadyState::NotReady)) => Availability::NotReadyYet,
        Some(Some(ReadyState::OsUpdateNeeded)) => Availability::OsUpdateNeeded,
        Some(Some(ReadyState::DisabledByUser)) => Availability::TurnedOff,
        Some(Some(ReadyState::NotSupportedOnCurrentSystem | ReadyState::NotCompatibleWithSystemHardware)) => Availability::NotSupported,
        // The capability is declared; without it (or a state this build doesn't know) the
        // model is as good as absent.
        Some(Some(ReadyState::CapabilityMissing | ReadyState::Other(_))) => Availability::NotSupported,
        Some(None) | None => Availability::Unknown,
    }
}

impl Availability {
    /// Whether AI insights can be offered: the model is ready, or Windows can make it so.
    pub fn usable(self) -> bool {
        matches!(self, Availability::Ready | Availability::NotReadyYet)
    }
}

/// Whether the AI insights buttons are shown: the person hasn't turned them off (Settings),
/// and the model is ready or can be made so.
pub fn offered() -> bool {
    crate::settings::get_bool(crate::settings::key::AI_INSIGHTS, true) && availability().usable()
}

/// Asks on a thread of its own (Windows may take a while to answer) and keeps the answer for
/// `availability`. Settings shows it; the log gets it only when Windows wouldn't answer.
pub fn ask_language_model_state() {
    let _ = std::thread::Builder::new().name("Language model".into()).spawn(|| {
        // (The thread ends with this, and its apartment with it.)
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            return;
        }
        let state = language_model_state();
        // (Unpackaged, Windows may have no such class at all: that is not a failure.)
        if let Err(why) = &state
            && crate::platform::is_packaged()
        {
            crate::log(&format!("On-device language model: Windows didn't say whether it has one: {why}"));
        }
        *STATE.lock().unwrap() = Some(state.ok());
    });
}

/// Why the model wrote nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The prompt is longer than the model takes.
    TooLong,
    /// Windows' content moderation blocked the prompt or the answer.
    Moderated,
    /// A policy on this computer does not allow the model.
    Policy,
    /// The model does not write in the prompt's language.
    Language,
    /// The graphics card has too little memory free for the model just now.
    NoMemory,
    /// Windows holds the model back while a game is played (Game Mode).
    GameMode,
    /// The answer passed `MAX_ANSWER_CHARS`: the model was repeating itself, and was stopped.
    RanOn,
    /// Windows says the model isn't ready, and may have to download it: ask the person, then
    /// call `ensure_ready` and ask the model again.
    NeedsDownload,
    /// Windows couldn't download the model.
    NotDownloaded,
    /// `cancel` was set.
    Cancelled,
    /// Anything else, for the log: the call that failed, or the status the model gave.
    Failed(String),
}

impl Refusal {
    /// The string table's sentence for it, shown in place of the answer (None: cancelled, or
    /// the person is asked about the download instead).
    pub fn key(&self) -> Option<&'static str> {
        Some(match self {
            Refusal::TooLong => "ai.refusal.toolong",
            Refusal::Moderated => "ai.refusal.moderated",
            Refusal::Policy => "ai.refusal.policy",
            Refusal::Language => "ai.refusal.language",
            Refusal::NoMemory => "ai.refusal.nomemory",
            Refusal::GameMode => "ai.refusal.gamemode",
            Refusal::RanOn => "ai.refusal.ranon",
            Refusal::NotDownloaded => "ai.refusal.notdownloaded",
            Refusal::Failed(_) => "ai.refusal.failed",
            Refusal::NeedsDownload | Refusal::Cancelled => return None,
        })
    }
}

/// A debug build takes this variable's text for the model's answer (and the model for
/// ready), so that what is built on the model can be tried on a computer without one: the
/// answer arrives a few words at a time. `status:3` (any `LanguageModelResponseStatus`) stands
/// for a response of that status; `download` for a model Windows has yet to download, which
/// answers once `ensure_ready` was called.
fn fake() -> Option<String> {
    if cfg!(debug_assertions) { std::env::var("BETTEREVENTVIEWER_FAKE_MODEL").ok().filter(|s| !s.is_empty()) } else { None }
}

const FAKE_DOWNLOAD: &str = "download";
static FAKE_DOWNLOADED: AtomicBool = AtomicBool::new(false);

/// Set for the trial, which nobody is asked in.
static NEVER_ASK: AtomicBool = AtomicBool::new(false);

/// Lets the model be started though Windows says it isn't ready, without `ensure_ready`, until
/// the app closes: for the trial, which a developer runs by hand.
pub fn allow_when_not_ready() {
    NEVER_ASK.store(true, Ordering::Relaxed);
}

/// Has Windows make the model ready (`EnsureReadyAsync`), downloading it if it must, on a
/// computer that can run it. Blocks until it is done (it can take many minutes), so it is for a
/// background thread; setting `cancel` stops waiting. Only after `Refusal::NeedsDownload`, when
/// the person agreed; that is remembered, so that they aren't asked each time the app starts.
pub fn ensure_ready(cancel: &AtomicBool) -> Result<(), Refusal> {
    let started = std::time::Instant::now();
    let result = if fake().is_some() {
        std::thread::sleep(Duration::from_millis(3000));
        if cancel.load(Ordering::Relaxed) {
            Err(Refusal::Cancelled)
        } else {
            FAKE_DOWNLOADED.store(true, Ordering::Relaxed);
            Ok(())
        }
    } else {
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        // (Windows may fail to make ready a model that is there and answers, as it may say
        // `NotReady` of it: so the model is tried before saying that there is none.)
        ensure_ready_with_windows(cancel).or_else(|why| match why {
            Refusal::Cancelled => Err(why),
            _ => create_with_windows(cancel).map(|model| drop(Close(model.cast().ok()))).map_err(|e| match e {
                Refusal::Cancelled => e,
                _ => why,
            }),
        })
    };
    if result.is_ok() {
        if fake().is_none() {
            crate::settings::set_bool(crate::settings::key::AI_DOWNLOAD_AGREED, true);
        }
        *STATE.lock().unwrap() = Some(language_model_state().ok());
    }
    if let Err(why) = &result
        && *why != Refusal::Cancelled
    {
        crate::log(&format!("On-device language model: not downloaded after {} s: {why:?}", started.elapsed().as_secs()));
    }
    result
}

fn ensure_ready_with_windows(cancel: &AtomicBool) -> Result<(), Refusal> {
    let failed = |what: &str, e: windows_core::Error| Refusal::Failed(format!("{what}: {e:?}"));
    let statics = windows_core::factory::<LanguageModel, ILanguageModelStatics>().map_err(|e| failed("no LanguageModel class", e))?;
    type Start = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    type GetObject = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    type GetNumber = unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT;
    // EnsureReadyAsync(): IAsyncOperationWithProgress<AIFeatureReadyResult, Double>.
    let result = unsafe {
        let mut operation = std::ptr::null_mut();
        let f: Start = std::mem::transmute(slot(statics.as_raw(), ENSURE_READY_ASYNC));
        f(statics.as_raw(), &mut operation).ok().map_err(|e| failed("EnsureReadyAsync", e))?;
        let operation = IInspectable::from_raw(operation);
        wait(&operation, cancel).map_err(|e| e.unwrap_or_else(|e| failed("EnsureReadyAsync", e)))?;
        let mut result = std::ptr::null_mut();
        let f: GetObject = std::mem::transmute(slot(operation.as_raw(), PROGRESS_OPERATION_GET_RESULTS));
        f(operation.as_raw(), &mut result).ok().map_err(|e| failed("EnsureReadyAsync results", e))?;
        IInspectable::from_raw(result)
    };
    let result: IAIFeatureReadyResult = result.cast().map_err(|e| failed("no IAIFeatureReadyResult", e))?;
    let (mut status, mut error) = (-1, 0);
    unsafe {
        let f: GetNumber = std::mem::transmute(slot(result.as_raw(), READY_STATUS));
        f(result.as_raw(), &mut status).ok().map_err(|e| failed("get_Status", e))?;
        let f: GetNumber = std::mem::transmute(slot(result.as_raw(), READY_EXTENDED_ERROR));
        let _ = f(result.as_raw(), &mut error);
    }
    // AIFeatureReadyResultState: 1 Success, 2 Failure.
    match status {
        1 => Ok(()),
        _ => {
            crate::log(&format!("On-device language model: download status {status}, error 0x{error:08X}"));
            Err(Refusal::NotDownloaded)
        }
    }
}

/// How much of `prompt` the model can read, in characters (`GetUsablePromptLength`): all of
/// it when it fits. None when there is no model to ask.
pub fn usable_length(prompt: &str) -> Option<usize> {
    if fake().is_some() {
        return Some(prompt.chars().count());
    }
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let model = create(&AtomicBool::new(false)).ok()?;
    let _close = Close(model.cast().ok());
    let model: ILanguageModel2 = model.cast().ok()?;
    type GetLength = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut u64) -> HRESULT;
    let prompt = HSTRING::from(prompt);
    let mut length = 0u64;
    unsafe {
        let f: GetLength = std::mem::transmute(slot(model.as_raw(), GET_USABLE_PROMPT_LENGTH));
        f(model.as_raw(), std::mem::transmute_copy(&prompt), &mut length).ok().ok()?;
    }
    // (The length counts UTF-16 units: the characters of the prompt up to there.)
    let units: Vec<u16> = prompt.iter().take(length as usize).copied().collect();
    Some(String::from_utf16_lossy(&units).chars().count())
}

/// The model's answer to `prompt`, as Windows wrote it (with its invisible mark: see
/// `visible`). Blocks until it is written (seconds to a minute), so it is for a background
/// thread; `on_text` is called with the answer so far each time the model writes more (on
/// another thread), and setting `cancel` stops it. Why there was no answer goes to the log
/// (not when cancelled, or when the model is yet to be downloaded), never the prompt or the
/// answer.
pub fn generate(prompt: &str, cancel: &AtomicBool, on_text: impl Fn(&str) + Send + Sync + 'static) -> Result<String, Refusal> {
    let started = std::time::Instant::now();
    let result = match fake() {
        Some(text) => fake_answer(&text, cancel, &on_text),
        None => {
            // (A thread that already has an apartment keeps it.)
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            generate_with_model(prompt, cancel, Box::new(on_text))
        }
    };
    if let Err(why) = &result
        && !matches!(why, Refusal::Cancelled | Refusal::NeedsDownload)
    {
        crate::log(&format!(
            "On-device language model: no answer to a prompt of {} characters, after {} ms: {why:?}",
            prompt.chars().count(),
            started.elapsed().as_millis()
        ));
    }
    result
}

/// The stand-in's answer (see `fake`): a few words at a time.
fn fake_answer(text: &str, cancel: &AtomicBool, on_text: &dyn Fn(&str)) -> Result<String, Refusal> {
    std::thread::sleep(Duration::from_millis(800));
    if let Some(status) = text.strip_prefix("status:").and_then(|s| s.parse().ok()) {
        return answer_of(status, String::new());
    }
    if text == FAKE_DOWNLOAD && !FAKE_DOWNLOADED.load(Ordering::Relaxed) {
        return Err(Refusal::NeedsDownload);
    }
    let mut so_far = String::new();
    for word in text.split_inclusive(' ') {
        if cancel.load(Ordering::Relaxed) {
            return Err(Refusal::Cancelled);
        }
        so_far.push_str(word);
        if runs_on(&so_far) {
            return Err(Refusal::RanOn);
        }
        on_text(&so_far);
        std::thread::sleep(Duration::from_millis(60));
    }
    answer_of(0, so_far)
}

/// Whether the person must be asked before the model is started: Windows says it isn't ready,
/// and they haven't agreed to a download.
fn must_ask(state: &Result<ReadyState, String>, agreed: bool) -> bool {
    !agreed && *state == Ok(ReadyState::NotReady)
}

/// The model, started; `NeedsDownload`, with nothing started, when the person must be asked
/// first. Microsoft documents only `EnsureReadyAsync` as downloading the model, but doesn't say
/// what `CreateAsync` does when the model is missing, so neither is called before they agree.
/// Once they have, it is started whatever Windows says of its state: Windows has said `NotReady`
/// of a model that then answered (docs/specs/ai-insights.md, "Results"). If it then won't start,
/// it is probably gone (Windows lets people remove it), and they are asked again.
fn create(cancel: &AtomicBool) -> Result<IInspectable, Refusal> {
    use crate::settings::{get_bool, key::AI_DOWNLOAD_AGREED, set_bool};
    let never_ask = NEVER_ASK.load(Ordering::Relaxed);
    if must_ask(&language_model_state(), never_ask || get_bool(AI_DOWNLOAD_AGREED, false)) {
        return Err(Refusal::NeedsDownload);
    }
    match create_with_windows(cancel) {
        Ok(model) => {
            *STATE.lock().unwrap() = Some(Some(ReadyState::Ready));
            Ok(model)
        }
        Err(Refusal::Failed(why)) if must_ask(&language_model_state(), never_ask) => {
            crate::log(&format!("On-device language model: not ready, and it didn't start: {why}"));
            set_bool(AI_DOWNLOAD_AGREED, false);
            Err(Refusal::NeedsDownload)
        }
        Err(why) => Err(why),
    }
}

/// `LanguageModel.CreateAsync()`, waited for.
fn create_with_windows(cancel: &AtomicBool) -> Result<IInspectable, Refusal> {
    let failed = |what: &str, e: windows_core::Error| Refusal::Failed(format!("{what}: {e:?}"));
    let statics = windows_core::factory::<LanguageModel, ILanguageModelStatics>().map_err(|e| failed("no LanguageModel class", e))?;
    type Start = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    type GetObject = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    unsafe {
        let mut operation = std::ptr::null_mut();
        let f: Start = std::mem::transmute(slot(statics.as_raw(), CREATE_ASYNC));
        f(statics.as_raw(), &mut operation).ok().map_err(|e| failed("CreateAsync", e))?;
        let operation = IInspectable::from_raw(operation);
        wait(&operation, cancel).map_err(|e| e.unwrap_or_else(|e| failed("CreateAsync", e)))?;
        let mut model = std::ptr::null_mut();
        let f: GetObject = std::mem::transmute(slot(operation.as_raw(), OPERATION_GET_RESULTS));
        f(operation.as_raw(), &mut model).ok().map_err(|e| failed("CreateAsync results", e))?;
        Ok(IInspectable::from_raw(model))
    }
}

/// `LanguageModelOptions` with the randomness the app asks for (Windows' content filter as it
/// is by default).
fn options() -> Result<IInspectable, Refusal> {
    let failed = |what: &str, e: windows_core::Error| Refusal::Failed(format!("{what}: {e:?}"));
    let factory =
        windows_core::factory::<LanguageModelOptions, IActivationFactory>().map_err(|e| failed("no LanguageModelOptions class", e))?;
    type Activate = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    type PutFloat = unsafe extern "system" fn(*mut c_void, f32) -> HRESULT;
    type PutUint = unsafe extern "system" fn(*mut c_void, u32) -> HRESULT;
    unsafe {
        let mut instance = std::ptr::null_mut();
        let f: Activate = std::mem::transmute(slot(factory.as_raw(), ACTIVATE_INSTANCE));
        f(factory.as_raw(), &mut instance).ok().map_err(|e| failed("LanguageModelOptions()", e))?;
        let instance = IInspectable::from_raw(instance);
        let options: ILanguageModelOptions = instance.cast().map_err(|e| failed("no ILanguageModelOptions", e))?;
        let f: PutFloat = std::mem::transmute(slot(options.as_raw(), PUT_TEMPERATURE));
        f(options.as_raw(), TEMPERATURE).ok().map_err(|e| failed("put_Temperature", e))?;
        let f: PutUint = std::mem::transmute(slot(options.as_raw(), PUT_TOP_K));
        f(options.as_raw(), TOP_K).ok().map_err(|e| failed("put_TopK", e))?;
        Ok(instance)
    }
}

fn generate_with_model(prompt: &str, cancel: &AtomicBool, on_text: Box<dyn Fn(&str) + Send + Sync>) -> Result<String, Refusal> {
    let failed = |what: &str, e: windows_core::Error| Refusal::Failed(format!("{what}: {e:?}"));
    type StartWithTextAndOptions = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
    type SetHandler = unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT;
    type GetObject = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    type GetText = unsafe extern "system" fn(*mut c_void, *mut HSTRING) -> HRESULT;
    type GetNumber = unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT;

    let model = create(cancel)?;
    // (Closed when this returns, so that the model does not stay loaded for the app's sake.)
    let _close = Close(model.cast().ok());
    let model: ILanguageModel2 = model.cast().map_err(|e| failed("no ILanguageModel2", e))?;
    let options = options()?;
    let ran_on = Arc::new(AtomicBool::new(false));
    let progress: IResponseProgress = Progress { text: Mutex::new(String::new()), ran_on: ran_on.clone(), on_text }.into();

    // model.GenerateResponseAsync(prompt, options):
    // IAsyncOperationWithProgress<LanguageModelResponseResult, String>.
    let prompt = HSTRING::from(prompt);
    let response = unsafe {
        let mut operation = std::ptr::null_mut();
        let f: StartWithTextAndOptions = std::mem::transmute(slot(model.as_raw(), GENERATE_RESPONSE_ASYNC));
        f(model.as_raw(), std::mem::transmute_copy(&prompt), options.as_raw(), &mut operation)
            .ok()
            .map_err(|e| failed("GenerateResponseAsync", e))?;
        let operation = IInspectable::from_raw(operation);
        let f: SetHandler = std::mem::transmute(slot(operation.as_raw(), PROGRESS_OPERATION_PUT_PROGRESS));
        // (Without it the answer comes whole at the end: not a reason to give up.)
        if let Err(e) = f(operation.as_raw(), progress.as_raw()).ok() {
            crate::log(&format!("On-device language model: put_Progress: {e:?}"));
        }
        let waited = wait_until(&operation, || cancel.load(Ordering::Relaxed) || ran_on.load(Ordering::Relaxed));
        if ran_on.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
            return Err(Refusal::RanOn);
        }
        waited.map_err(|e| e.unwrap_or_else(|e| failed("GenerateResponseAsync", e)))?;
        let mut response = std::ptr::null_mut();
        let f: GetObject = std::mem::transmute(slot(operation.as_raw(), PROGRESS_OPERATION_GET_RESULTS));
        f(operation.as_raw(), &mut response).ok().map_err(|e| failed("GenerateResponseAsync results", e))?;
        IInspectable::from_raw(response)
    };
    let response: ILanguageModelResponseResult = response.cast().map_err(|e| failed("no ILanguageModelResponseResult", e))?;
    let (mut status, mut text) = (-1, HSTRING::new());
    unsafe {
        let f: GetNumber = std::mem::transmute(slot(response.as_raw(), GET_STATUS));
        f(response.as_raw(), &mut status).ok().map_err(|e| failed("get_Status", e))?;
        let f: GetText = std::mem::transmute(slot(response.as_raw(), GET_TEXT));
        f(response.as_raw(), &mut text).ok().map_err(|e| failed("get_Text", e))?;
    }
    answer_of(status, text.to_string_lossy())
}

/// Closes the model (`IClosable`) when dropped.
struct Close(Option<IClosable>);
impl Drop for Close {
    fn drop(&mut self) {
        if let Some(model) = &self.0 {
            let _ = model.Close();
        }
    }
}

/// The model's text as it is shown and read out: without the characters that draw nothing,
/// which Windows puts into the model's text to mark it as written by a model (seen: U+200B
/// U+034F U+2060 U+200B inside "Event IDs"). A screen reader and line breaking trip on them.
/// The text that is copied out of the app keeps them. The joiners that some scripts need stay.
pub fn visible(text: &str) -> String {
    let shown = |c: &char| !matches!(c, '\u{200B}' | '\u{2060}' | '\u{FEFF}' | '\u{034F}' | '\u{00AD}');
    text.chars().filter(shown).collect::<String>().trim().to_string()
}

/// Whether an answer so far is longer than any the app takes.
fn runs_on(text: &str) -> bool {
    text.chars().count() > MAX_ANSWER_CHARS
}

/// What a response of this `LanguageModelResponseStatus` (the values of the metadata) and
/// text comes to: the text as Windows wrote it, without the space around it.
fn answer_of(status: i32, text: String) -> Result<String, Refusal> {
    match status {
        // (Seen here only when Windows told of no progress.)
        0 if runs_on(&text) => Err(Refusal::RanOn),
        0 if !visible(&text).is_empty() => Ok(text.trim().to_string()),
        0 => Err(Refusal::Failed("an empty answer".into())),
        2 => Err(Refusal::Policy),
        3 => Err(Refusal::TooLong),
        4 | 5 => Err(Refusal::Moderated),
        8 | 9 => Err(Refusal::Language),
        10 => Err(Refusal::NoMemory),
        11 => Err(Refusal::GameMode),
        other => Err(Refusal::Failed(format!("response status {other}"))),
    }
}

/// Waits for an asynchronous operation to end, cancelling it once `cancel` is set. The inner
/// error is the operation's own.
fn wait(operation: &IInspectable, cancel: &AtomicBool) -> Result<(), Result<Refusal, windows_core::Error>> {
    wait_until(operation, || cancel.load(Ordering::Relaxed))
}

/// `wait`, cancelling the operation once `stop` says so.
fn wait_until(operation: &IInspectable, stop: impl Fn() -> bool) -> Result<(), Result<Refusal, windows_core::Error>> {
    let info: IAsyncInfo = operation.cast().map_err(Err)?;
    let mut cancelled = false;
    loop {
        match info.Status().map_err(Err)? {
            AsyncStatus::Started => {}
            AsyncStatus::Completed => return Ok(()),
            AsyncStatus::Canceled => return Err(Ok(Refusal::Cancelled)),
            _ => return Err(Err(windows_core::Error::from_hresult(info.ErrorCode().map_err(Err)?))),
        }
        if !cancelled && stop() {
            cancelled = true;
            let _ = info.Cancel();
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_states_are_those_of_the_metadata() {
        assert_eq!(ReadyState::from(0), ReadyState::Ready);
        assert_eq!(ReadyState::from(1), ReadyState::NotReady);
        assert_eq!(ReadyState::from(4), ReadyState::CapabilityMissing);
        assert_eq!(ReadyState::from(6), ReadyState::OsUpdateNeeded);
        assert_eq!(ReadyState::from(9), ReadyState::Other(9));
    }

    #[test]
    fn responses_are_read_by_their_status() {
        assert_eq!(answer_of(0, " It restarted. \n".into()), Ok("It restarted.".into()));
        assert_eq!(answer_of(3, String::new()), Err(Refusal::TooLong));
        assert_eq!(answer_of(4, String::new()), Err(Refusal::Moderated));
        assert_eq!(answer_of(5, String::new()), Err(Refusal::Moderated));
        assert_eq!(answer_of(2, String::new()), Err(Refusal::Policy));
        assert_eq!(answer_of(9, String::new()), Err(Refusal::Language));
        assert_eq!(answer_of(10, String::new()), Err(Refusal::NoMemory));
        assert_eq!(answer_of(11, String::new()), Err(Refusal::GameMode));
        assert!(matches!(answer_of(6, "x".into()), Err(Refusal::Failed(_))));
        // An answer of nothing but Windows' mark is no answer.
        assert!(matches!(answer_of(0, " \u{200B}\u{2060} ".into()), Err(Refusal::Failed(_))));
    }

    #[test]
    fn an_answer_that_runs_on_is_stopped() {
        let long = "Total time: 2.48 seconds. ".repeat(80);
        assert_eq!(answer_of(0, long.clone()), Err(Refusal::RanOn));
        assert!(answer_of(0, "x".repeat(MAX_ANSWER_CHARS)).is_ok());

        // As it arrives: what is handed on stays within the limit, and the handler says so.
        let ran_on = Arc::new(AtomicBool::new(false));
        let longest = Arc::new(Mutex::new(0));
        let on_text = {
            let longest = longest.clone();
            Box::new(move |t: &str| *longest.lock().unwrap() = t.chars().count())
        };
        let progress: IResponseProgress = Progress { text: Mutex::new(String::new()), ran_on: ran_on.clone(), on_text }.into();
        for word in long.split_inclusive(' ') {
            let piece = HSTRING::from(word);
            let _ = unsafe { progress.invoke(std::ptr::null_mut(), std::mem::transmute_copy(&piece)) };
        }
        assert!(ran_on.load(Ordering::Relaxed));
        let longest = *longest.lock().unwrap();
        assert!(longest <= MAX_ANSWER_CHARS && longest > MAX_ANSWER_CHARS - 20, "{longest}");
    }

    #[test]
    fn a_model_that_is_not_ready_may_still_be_offered() {
        assert!(Availability::NotReadyYet.usable());
        // The person is asked about the download: there is no sentence in the answer's place.
        assert_eq!(Refusal::NeedsDownload.key(), None);
    }

    #[test]
    fn the_person_is_asked_before_a_model_that_is_not_ready_is_started() {
        assert!(must_ask(&Ok(ReadyState::NotReady), false));
        // Not again once they agreed, and not for a model that is ready.
        assert!(!must_ask(&Ok(ReadyState::NotReady), true));
        assert!(!must_ask(&Ok(ReadyState::Ready), false));
    }

    #[test]
    fn the_mark_is_kept_in_the_answer_and_not_shown() {
        let marked = "Event\u{200B}\u{034F}\u{2060}\u{200B} IDs";
        // The answer keeps it, for copying; what is shown and read out does not.
        assert_eq!(answer_of(0, marked.into()), Ok(marked.into()));
        assert_eq!(visible(marked), "Event IDs");
        // (A joiner that a script needs is not one of them.)
        assert_eq!(visible("\u{0915}\u{094D}\u{200D}"), "\u{0915}\u{094D}\u{200D}");
    }

    #[test]
    fn the_progress_handler_iid_is_its_signature() {
        let computed = windows_core::GUID::from_signature(windows_core::imp::ConstBuffer::from_slice(PROGRESS_SIGNATURE.as_bytes()));
        assert_eq!(IResponseProgress::IID, computed);
    }

    /// The newest AI component in the NuGet cache (where `package.ps1` puts it), for checking
    /// what is declared here against its metadata.
    fn metadata(file: &str) -> Option<std::path::PathBuf> {
        let cache = std::env::var_os("NUGET_PACKAGES")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".nuget\\packages"));
        // (package.ps1 puts what it downloads in the cache's nuget folder.)
        let roots = [cache.join("microsoft.windowsappsdk.ai"), cache.join("nuget").join("microsoft.windowsappsdk.ai")];
        let mut versions: Vec<(Vec<u32>, std::path::PathBuf)> = roots
            .iter()
            .filter_map(|root| std::fs::read_dir(root).ok())
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let version = name.split('.').map(|p| p.parse().ok()).collect::<Option<Vec<u32>>>()?;
                Some((version, e.path().join("metadata").join(file)))
            })
            .filter(|(_, p)| p.exists())
            .collect();
        versions.sort();
        versions.pop().map(|(_, p)| p)
    }

    /// The IIDs and slots declared by hand are the metadata's: a new Windows App SDK that moves
    /// them fails here rather than calling the wrong method.
    #[test]
    fn the_interfaces_declared_by_hand_are_the_metadatas() {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/winmd-interface.ps1");
        let (Some(text), Some(ai)) = (metadata("Microsoft.Windows.AI.Text.winmd"), metadata("Microsoft.Windows.AI.winmd")) else {
            panic!("the AI component is not in the NuGet cache: package.ps1 puts it there");
        };
        let mut listing = String::new();
        for (winmd, names) in [
            (&text, "ILanguageModelStatics,ILanguageModel2,ILanguageModelOptions,ILanguageModelResponseResult"),
            (&ai, "IAIFeatureReadyResult"),
        ] {
            let out = std::process::Command::new("pwsh")
                .args(["-NoProfile", "-File", script, "-Names", names, "-Winmd"])
                .arg(winmd)
                .args(["-Parameters"])
                .output()
                .expect("pwsh");
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            listing.push_str(&String::from_utf8_lossy(&out.stdout));
        }
        for (name, iid) in DECLARED {
            let line =
                listing.lines().find(|l| l.starts_with(&format!("{name} "))).unwrap_or_else(|| panic!("{name} is not in the metadata"));
            assert!(line.to_lowercase().contains(&format!("{iid:?}").to_lowercase()), "{name}: the metadata says {line}");
        }
        for (name, index, method) in SLOTS {
            let block: String = listing
                .split(&format!("{name} "))
                .nth(1)
                .unwrap_or_default()
                .lines()
                .skip(1)
                .take_while(|l| l.starts_with("   "))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(block.contains(&format!("[{index}] {method}")), "{name}: slot {index} is not {method}:\n{block}");
        }
    }
}
