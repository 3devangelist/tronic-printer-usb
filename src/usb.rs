//! The USB worker: commands in, events out, on its own thread.
//!
//! The Tronic 5890 is a plain printer-class device (`VID_09C7&PID_0020`). It is only on the bus
//! while it is really switched on, so "is it there?" is a question for the system, not for the
//! printer: the worker lists what is present about once a second and never holds the device open.
//! It opens it only to print or to ask something (battery, model, state) and closes it straight
//! away, so other programs can still use it.
//!
//! There is no flow control over the cable: the printer swallows what it is sent and spoils the top
//! of the ticket when its memory fills up. [`print_ticket`] therefore paces the bands by the clock,
//! with the rhythm that was proven on paper.
//!
//! What depends on the system is only [`Bus`] (who is there, open it) and [`Port`] (write, read).
//! Pace, states, errors and the watching are common code. Windows has its backend in `win` and
//! Linux in `linux`; another system needs those two traits and a line in [`real_bus`]. The tests (and `TRONIC_FAKE_PRINTER`)
//! run the very same worker against [`fake`].

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use rune::Waker;
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::protocol::{self, PrinterState};

/// What the printer is called on screen. The device itself only says `APRT D1S`.
pub const NAME: &str = "Tronic 5890";

/// How often the system is asked whether the printer is there.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// How often the battery and state are asked again while the printer sits there.
const REFRESH_EVERY: Duration = Duration::from_secs(60);
/// The nap between two turns of the worker when there is nothing to do.
const NAP: Duration = Duration::from_millis(100);

/// One read waits this long at most.
const READ_WAIT: Duration = Duration::from_millis(400);
/// How long the printer gets to answer a question, and to say its goodbye after STOP.
const ANSWER_WAIT: Duration = Duration::from_millis(1200);
const GOODBYE_WAIT: Duration = Duration::from_millis(400);
/// The pause after an empty read, so a driver that answers "nothing" at once is not hammered.
const EMPTY_PAUSE: Duration = Duration::from_millis(50);

/// The rhythm proven on paper: this many bands straight away, then one every [`BAND_PAUSE`]...
const FIRST_BANDS: usize = 4;
const BAND_PAUSE: Duration = Duration::from_millis(250);
/// ...and never more than about this many lines (8.5 KB) waiting inside the printer. Sending too
/// slowly is no safer: when its memory runs dry the paper stops, which leaves a white line.
const MAX_WAITING_LINES: usize = 177;
/// How fast a band is taken to burn. The same photo had white lines at 54 and none at 80. A band
/// that is mostly black keeps the older, slower figure: the faster one is not proven on those.
const LINES_PER_SECOND: f64 = 80.0;
const DARK_LINES_PER_SECOND: f64 = 54.0;
/// The share of black dots from which a band counts as mostly black.
const DARK_SHARE: f64 = 0.6;
/// How long the printer gets to finish after the last byte was sent.
const FINISH_LIMIT: Duration = Duration::from_secs(30);
/// How many times the state is asked before giving up on a printer that does not answer.
const STATE_TRIES: usize = 3;

/// Whether this system has a backend. The tests always run on the pretend printer.
pub const SUPPORTED: bool = cfg!(any(windows, target_os = "linux", test));

/// Said, everywhere, when a print is asked for and no printer is there.
pub const NOT_THERE: &str = if SUPPORTED {
    "The printer is not detected. Plug in the USB cable, then hold the printer's button until its light starts blinking (about 3 seconds)."
} else {
    "Printing over USB is not supported on this system yet."
};

pub enum Cmd {
    /// Ask the battery and the state again now.
    Refresh,
    /// One or more complete jobs, as `protocol::job_with_feed` makes them, one after the other.
    Print(Vec<Vec<u8>>),
}

/// What the printer says about itself. Every part is `None` until it has answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    pub model: Option<String>,
    pub firmware: Option<String>,
    pub battery: Option<u8>,
    pub state: Option<PrinterState>,
}

pub enum Event {
    /// The printer showed up on the cable.
    Connected(String),
    /// It is gone: unplugged, switched off, or asleep.
    Disconnected,
    Info(DeviceInfo),
    Progress(f32),
    PrintDone,
    Error(String),
}

/// Where the printers are looked for.
pub trait Bus {
    /// The device paths of the printers that are there now. Looking must not open them.
    fn find(&mut self) -> Vec<String>;
    fn open(&mut self, path: &str) -> Result<Box<dyn Port>, String>;
}

/// An open printer. Dropping it closes it.
pub trait Port {
    /// Send all of `data` as one write, or fail.
    fn write(&mut self, data: &[u8]) -> Result<(), String>;
    /// One read of at most `wait`: whatever has arrived, or nothing.
    fn read(&mut self, wait: Duration) -> Result<Vec<u8>, String>;
}

/// Time since some fixed moment, and a way to let it pass.
pub trait Clock {
    fn now(&self) -> Duration;
    fn sleep(&self, time: Duration);
}

struct RealClock(Instant);

impl Clock for RealClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// The backend of this system.
#[cfg(windows)]
fn real_bus() -> Box<dyn Bus> {
    Box::new(win::UsbBus)
}

#[cfg(target_os = "linux")]
fn real_bus() -> Box<dyn Bus> {
    Box::new(linux::UsbBus)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn real_bus() -> Box<dyn Bus> {
    Box::new(NoBus)
}

/// Systems without a backend yet: never a printer.
#[cfg(not(any(windows, target_os = "linux")))]
struct NoBus;

#[cfg(not(any(windows, target_os = "linux")))]
impl Bus for NoBus {
    fn find(&mut self) -> Vec<String> {
        Vec::new()
    }

    fn open(&mut self, _path: &str) -> Result<Box<dyn Port>, String> {
        Err(NOT_THERE.into())
    }
}

/// Start the worker. With `TRONIC_FAKE_PRINTER` set it talks to a pretend printer instead: the
/// window behaves as usual and no paper (and no USB) is involved.
pub fn spawn(waker: Waker) -> (UnboundedSender<Cmd>, Receiver<Event>) {
    let (cmd_tx, cmd_rx) = unbounded_channel();
    let (event_tx, event_rx) = channel();
    std::thread::Builder::new()
        .name("usb".into())
        .spawn(move || {
            let clock: Rc<dyn Clock> = Rc::new(RealClock(Instant::now()));
            let bus: Box<dyn Bus> = if std::env::var_os("TRONIC_FAKE_PRINTER").is_some() {
                let (bus, printer) = fake::printer(clock.clone());
                printer.borrow_mut().appears_at = Duration::from_millis(900);
                Box::new(bus)
            } else {
                if !SUPPORTED {
                    let _ = event_tx.send(Event::Error(NOT_THERE.into()));
                    waker();
                }
                real_bus()
            };
            let mut worker = Worker::new(bus, clock.clone(), cmd_rx, event_tx, waker);
            while worker.turn() {
                if worker.is_idle() {
                    clock.sleep(NAP);
                }
            }
        })
        .expect("spawn usb thread");
    (cmd_tx, event_rx)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Question {
    State,
    Battery,
    Model,
    Firmware,
}

pub struct Worker {
    bus: Box<dyn Bus>,
    clock: Rc<dyn Clock>,
    cmds: UnboundedReceiver<Cmd>,
    events: Sender<Event>,
    waker: Waker,
    /// The device path of the printer that is there now.
    path: Option<String>,
    looked_at: Option<Duration>,
    asked_at: Duration,
    /// Still to be asked, one per turn, so a print never waits behind all of them.
    questions: VecDeque<Question>,
    info: DeviceInfo,
}

impl Worker {
    pub fn new(bus: Box<dyn Bus>, clock: Rc<dyn Clock>, cmds: UnboundedReceiver<Cmd>, events: Sender<Event>, waker: Waker) -> Worker {
        Worker {
            bus,
            clock,
            cmds,
            events,
            waker,
            path: None,
            looked_at: None,
            asked_at: Duration::ZERO,
            questions: VecDeque::new(),
            info: DeviceInfo::default(),
        }
    }

    /// Nothing is waiting to be asked: the caller may nap before the next turn.
    fn is_idle(&self) -> bool {
        self.questions.is_empty()
    }

    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
        (self.waker)();
    }

    /// One round: a command if there is one, else a look at the bus and at most one question.
    /// False once the app is gone.
    pub fn turn(&mut self) -> bool {
        match self.cmds.try_recv() {
            Ok(Cmd::Print(job)) => {
                self.print(&job);
                return true;
            }
            Ok(Cmd::Refresh) => self.ask_again(),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return false,
        }
        let now = self.clock.now();
        if self.looked_at.is_none_or(|t| now.saturating_sub(t) >= LOOK_EVERY) {
            self.look();
        }
        if self.path.is_some() {
            if self.questions.is_empty() && now.saturating_sub(self.asked_at) >= REFRESH_EVERY {
                self.ask_again();
            }
            if let Some(question) = self.questions.pop_front() {
                self.ask(question);
            }
        }
        true
    }

    fn ask_again(&mut self) {
        if self.path.is_some() {
            self.asked_at = self.clock.now();
            self.questions = VecDeque::from([Question::State, Question::Battery]);
        }
    }

    /// See what is plugged in, and tell the app when that changed.
    fn look(&mut self) {
        self.looked_at = Some(self.clock.now());
        let found = self.bus.find();
        if self.path.as_ref().is_some_and(|p| found.contains(p)) {
            return;
        }
        if self.path.take().is_some() {
            self.questions.clear();
            self.info = DeviceInfo::default();
            self.emit(Event::Disconnected);
        }
        if let Some(path) = found.into_iter().next() {
            self.path = Some(path);
            self.asked_at = self.clock.now();
            self.questions = VecDeque::from([Question::State, Question::Battery, Question::Model, Question::Firmware]);
            self.emit(Event::Connected(NAME.into()));
        }
    }

    /// Ask one thing. No answer is not an error: the printer may be waking up, or just gone, and the
    /// next look tells.
    fn ask(&mut self, question: Question) {
        let Some(path) = self.path.clone() else { return };
        let Ok(mut port) = self.bus.open(&path) else { return };
        let clock = self.clock.clone();
        let mut query = |cmd: &[u8], enough: usize| exchange(port.as_mut(), clock.as_ref(), cmd, enough).unwrap_or_default();
        match question {
            Question::State => self.info.state = PrinterState::parse(&query(&protocol::QUERY_STATE, 1)),
            Question::Battery => self.info.battery = protocol::parse_battery(&query(&protocol::QUERY_BATTERY, 2)).or(self.info.battery),
            Question::Model => self.info.model = protocol::parse_text(&query(&protocol::QUERY_MODEL, 0)),
            Question::Firmware => self.info.firmware = protocol::parse_text(&query(&protocol::QUERY_FIRMWARE, 0)),
        }
        drop(port);
        self.emit(Event::Info(self.info.clone()));
    }

    /// Print, or say why not. A job that fails half-way is never tried again by itself: part of it
    /// may be on paper already.
    fn print(&mut self, job: &[Vec<u8>]) {
        // The last look may be a second old: a job must not start on a printer that just left.
        self.look();
        let result = match self.path.clone() {
            None => Err(NOT_THERE.to_string()),
            Some(path) => self.print_on(&path, job),
        };
        match result {
            Ok(()) => self.emit(Event::PrintDone),
            Err(why) => {
                let was_there = self.path.is_some();
                self.look();
                let gone = was_there && self.path.is_none();
                self.emit(Event::Error(if gone { "The printer went away while printing: the cable was pulled or it switched off. Look at the paper, then print again.".into() } else { why }));
            }
        }
        // The printer may have been busy for a while: its minute starts now.
        if self.path.is_some() {
            self.asked_at = self.clock.now();
        }
    }

    fn print_on(&mut self, path: &str, job: &[Vec<u8>]) -> Result<(), String> {
        if let Some(bad) = job.iter().find(|c| !protocol::is_allowed(c)) {
            return Err(format!("Refused to send a command this app does not know ({:02X?}).", &bad[..bad.len().min(6)]));
        }
        let mut port = self.bus.open(path)?;
        let state = ready_state(port.as_mut(), self.clock.as_ref())?;
        self.info.state = Some(state);
        if let Some(why) = state.trouble() {
            self.emit(Event::Info(self.info.clone()));
            return Err(why.into());
        }
        if state.printing() {
            return Err("The printer is still busy with something else, try again in a few seconds.".into());
        }
        let total: usize = job.iter().map(Vec::len).sum::<usize>().max(1);
        let mut sent = 0usize;
        self.emit(Event::Progress(0.0));
        for ticket in tickets(job) {
            print_ticket(port.as_mut(), self.clock.as_ref(), ticket, &mut |bytes: usize| {
                sent += bytes;
                // The last stretch is the printer's own: it is still burning what it was sent.
                self.emit(Event::Progress(0.95 * sent as f32 / total as f32));
            })?;
        }
        Ok(())
    }
}

/// The jobs inside a job: every copy starts with its own activation.
fn tickets(job: &[Vec<u8>]) -> Vec<&[Vec<u8>]> {
    let mut starts: Vec<usize> = job.iter().enumerate().filter(|(_, c)| c.as_slice() == protocol::ENABLE).map(|(i, _)| i).collect();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    starts.push(job.len());
    starts.windows(2).map(|w| &job[w[0]..w[1]]).filter(|t| !t.is_empty()).collect()
}

/// How long the printer is taken to need for one raster band.
fn burn_time(band: &[u8]) -> Duration {
    let dots = &band[protocol::BAND_HEADER..];
    let black: u32 = dots.iter().map(|b| b.count_ones()).sum();
    let dark = f64::from(black) >= DARK_SHARE * (dots.len() * 8) as f64;
    let speed = if dark { DARK_LINES_PER_SECOND } else { LINES_PER_SECOND };
    Duration::from_secs_f64(protocol::band_lines(band) as f64 / speed)
}

/// Send one ticket at the pace the printer burns it, then wait until it says it is done. `sent` is
/// told the size of every write. Each command is one write: nothing is cut into packets.
fn print_ticket(port: &mut dyn Port, clock: &dyn Clock, ticket: &[Vec<u8>], sent: &mut dyn FnMut(usize)) -> Result<(), String> {
    let mut start = Duration::ZERO;
    let mut next = Duration::ZERO;
    let mut bands = 0usize;
    // The bands taken to be still inside the printer, and how long the ones before them took.
    let mut inside: VecDeque<(usize, Duration)> = VecDeque::new();
    let (mut waiting, mut burnt) = (0usize, Duration::ZERO);
    for cmd in ticket {
        if protocol::is_band(cmd) {
            let lines = protocol::band_lines(cmd);
            inside.push_back((lines, burn_time(cmd)));
            waiting += lines;
            while waiting > MAX_WAITING_LINES {
                let Some((lines, time)) = inside.pop_front() else { break };
                waiting -= lines;
                burnt += time;
            }
            let now = clock.now();
            if bands == 0 {
                start = now;
            }
            if bands >= FIRST_BANDS {
                next = (next + BAND_PAUSE).max(now);
                next = next.max(start + burnt);
                clock.sleep(next.saturating_sub(now));
            } else {
                next = now;
            }
            bands += 1;
        }
        port.write(cmd)?;
        sent(cmd.len());
    }
    collect(port, clock, Duration::from_millis(600), 0)?;
    wait_until_done(port, clock)
}

/// Poll the state until the printer stops printing. A trouble has to be said twice in a row: a late
/// answer to something else must not be read as an open lid.
fn wait_until_done(port: &mut dyn Port, clock: &dyn Clock) -> Result<(), String> {
    let until = clock.now() + FINISH_LIMIT;
    let mut suspect = None;
    loop {
        if let Some(state) = PrinterState::parse(&exchange(port, clock, &protocol::QUERY_STATE, 1)?) {
            match state.trouble() {
                Some(why) if suspect == Some(why) => return Err(format!("{why} The ticket may be incomplete.")),
                Some(why) => suspect = Some(why),
                None if !state.printing() => return Ok(()),
                None => suspect = None,
            }
        }
        if clock.now() >= until {
            return Err("The printer did not say it finished: look at the paper before printing again.".into());
        }
    }
}

/// The state before a print. Asked again when there is no answer, and when it reports a trouble (see
/// [`wait_until_done`]).
fn ready_state(port: &mut dyn Port, clock: &dyn Clock) -> Result<PrinterState, String> {
    let mut last: Option<PrinterState> = None;
    for _ in 0..STATE_TRIES {
        let Some(state) = PrinterState::parse(&exchange(port, clock, &protocol::QUERY_STATE, 1)?) else { continue };
        if state.trouble().is_none() || last == Some(state) {
            return Ok(state);
        }
        last = Some(state);
    }
    last.ok_or_else(|| "The printer does not answer. Unplug the cable, switch the printer off and on again, then try once more.".to_string())
}

/// Ask one question, wrapped in the activation and the stop, and return the raw answer. `enough` is
/// the size of a complete answer; 0 when that is not known, and the whole wait is used.
fn exchange(port: &mut dyn Port, clock: &dyn Clock, query: &[u8], enough: usize) -> Result<Vec<u8>, String> {
    let job = protocol::query_job(query);
    let (stop, ask) = job.split_last().expect("a query has commands");
    for cmd in ask {
        port.write(cmd)?;
    }
    let answer = collect(port, clock, ANSWER_WAIT, enough)?;
    port.write(stop)?;
    collect(port, clock, GOODBYE_WAIT, 0)?;
    Ok(answer)
}

/// Read for `time`, or until `enough` bytes are in (when not 0).
fn collect(port: &mut dyn Port, clock: &dyn Clock, time: Duration, enough: usize) -> Result<Vec<u8>, String> {
    let until = clock.now() + time;
    let mut out = Vec::new();
    while clock.now() < until {
        let got = port.read(READ_WAIT)?;
        if got.is_empty() {
            clock.sleep(EMPTY_PAUSE);
        }
        out.extend(got);
        if enough > 0 && out.len() >= enough {
            break;
        }
    }
    Ok(out)
}

/// The real thing, through the interface of Windows' own USB printer driver (`usbprint`).
#[cfg(windows)]
mod win {
    use std::time::Duration;

    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_BUFFER_SMALL, CR_SUCCESS,
    };
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile};
    use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows::core::{Error, GUID, HRESULT, PCWSTR};

    use super::{Bus, Port};

    /// `GUID_DEVINTERFACE_USBPRINT`.
    const USBPRINT: GUID = GUID::from_u128(0x28d78fad_5a12_11d1_ae5b_0000f803a8c2);
    /// The part of a device path that says it is ours. The serial number that follows is not: every
    /// unit has its own.
    const DEVICE_ID: &str = "vid_09c7&pid_0020";
    /// A write that takes longer than this is stuck.
    const WRITE_WAIT: Duration = Duration::from_secs(8);

    const ERROR_ACCESS_DENIED: u32 = 5;
    const ERROR_SHARING_VIOLATION: u32 = 32;
    const ERROR_IO_PENDING: u32 = 997;

    fn is(error: &Error, win32: u32) -> bool {
        error.code() == HRESULT::from_win32(win32)
    }

    /// Whether a device path is one of our printers, whatever its serial number.
    fn is_ours(path: &str) -> bool {
        path.to_ascii_lowercase().contains(DEVICE_ID)
    }

    pub struct UsbBus;

    impl Bus for UsbBus {
        fn find(&mut self) -> Vec<String> {
            // The list can grow between asking its size and asking for it: try again then.
            for _ in 0..3 {
                let mut len = 0u32;
                // SAFETY: both pointers are valid for the call; a null device id means "any device".
                let sized = unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, &USBPRINT, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) };
                if sized != CR_SUCCESS || len <= 1 {
                    return Vec::new();
                }
                let mut list = vec![0u16; len as usize];
                // SAFETY: the buffer's length travels with the slice.
                let listed = unsafe { CM_Get_Device_Interface_ListW(&USBPRINT, PCWSTR::null(), &mut list, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) };
                if listed == CR_SUCCESS {
                    return list.split(|c| *c == 0).filter(|p| !p.is_empty()).map(String::from_utf16_lossy).filter(|p| is_ours(p)).collect();
                }
                if listed != CR_BUFFER_SMALL {
                    return Vec::new();
                }
            }
            Vec::new()
        }

        fn open(&mut self, path: &str) -> Result<Box<dyn Port>, String> {
            let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: `wide` is null-terminated and outlives the call.
            let opened = unsafe {
                CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    GENERIC_READ.0 | GENERIC_WRITE.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED,
                    None,
                )
            };
            match opened {
                Ok(handle) => Ok(Box::new(UsbPort(Owned(handle)))),
                Err(e) if is(&e, ERROR_ACCESS_DENIED) || is(&e, ERROR_SHARING_VIOLATION) => Err("Another program is using the printer.".into()),
                Err(e) => Err(format!("The printer could not be opened: {}", e.message())),
            }
        }
    }

    /// A handle that closes itself.
    struct Owned(HANDLE);

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: the handle came from Windows and is closed once, here.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    struct UsbPort(Owned);

    impl UsbPort {
        /// Start an overlapped operation with `start` and wait for it, cancelling it after `wait`.
        /// Returns how many bytes went through and whether it was cut short. It never returns while
        /// Windows may still use the `OVERLAPPED` or the caller's buffer.
        fn run(&self, wait: Duration, start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> windows::core::Result<()>) -> Result<(usize, bool), Error> {
            // SAFETY: no name, no security attributes; the event is closed by `Owned`.
            let event = Owned(unsafe { CreateEventW(None, true, false, PCWSTR::null()) }?);
            let mut overlapped = OVERLAPPED { hEvent: event.0, ..Default::default() };
            let shared: *mut OVERLAPPED = &mut overlapped;
            let handle = self.0.0;
            if let Err(e) = start(handle, shared) {
                if !is(&e, ERROR_IO_PENDING) {
                    return Err(e);
                }
            }
            // SAFETY: the event and the file handle are open; `shared` lives until the end of this
            // function, and the last call waits until Windows is done with it.
            unsafe {
                let late = WaitForSingleObject(event.0, wait.as_millis() as u32) != WAIT_OBJECT_0;
                if late {
                    let _ = CancelIoEx(handle, Some(shared.cast_const()));
                }
                let mut moved = 0u32;
                match GetOverlappedResult(handle, shared.cast_const(), &mut moved, true) {
                    Ok(()) => Ok((moved as usize, late)),
                    // Cancelled: whatever went through before that still counts.
                    Err(_) if late => Ok((moved as usize, true)),
                    Err(e) => Err(e),
                }
            }
        }
    }

    impl Port for UsbPort {
        fn write(&mut self, data: &[u8]) -> Result<(), String> {
            // SAFETY: `run` does not return before Windows is done with `data`.
            let result = self.run(WRITE_WAIT, |handle, overlapped| unsafe { WriteFile(handle, Some(data), None, Some(overlapped)) });
            match result {
                Ok((sent, _)) if sent == data.len() => Ok(()),
                Ok((_, true)) => Err("The printer stopped taking data.".into()),
                Ok((sent, false)) => Err(format!("The printer took only {sent} of {} bytes.", data.len())),
                Err(e) => Err(format!("Sending to the printer failed: {}", e.message())),
            }
        }

        fn read(&mut self, wait: Duration) -> Result<Vec<u8>, String> {
            let mut buffer = vec![0u8; 512];
            // SAFETY: `run` does not return before Windows is done with `buffer`.
            let result = self.run(wait, |handle, overlapped| unsafe { ReadFile(handle, Some(&mut buffer[..]), None, Some(overlapped)) });
            match result {
                Ok((got, _)) => {
                    buffer.truncate(got);
                    Ok(buffer)
                }
                Err(e) => Err(format!("Reading from the printer failed: {}", e.message())),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::is_ours;

        #[test]
        fn only_the_tronic_is_ours_and_any_serial_number_will_do() {
            assert!(is_ours(r"\\?\usb#vid_09c7&pid_0020#ABC123#{28d78fad-5a12-11d1-ae5b-0000f803a8c2}"));
            assert!(is_ours(r"\\?\USB#VID_09C7&PID_0020#other#{28d78fad-5a12-11d1-ae5b-0000f803a8c2}"));
            assert!(!is_ours(r"\\?\usb#vid_04b8&pid_0020#x#{28d78fad-5a12-11d1-ae5b-0000f803a8c2}"));
            assert!(!is_ours(""));
        }
    }
}

/// The real thing, through the kernel's own USB printer driver (`usblp`), which makes a
/// `/dev/usb/lpN` for every printer.
#[cfg(target_os = "linux")]
mod linux {
    use std::fs::{File, OpenOptions};
    use std::io::{ErrorKind, Read, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use super::{Bus, Port};

    const VENDOR: &str = "09c7";
    const PRODUCT: &str = "0020";
    /// The same number on x86-64 and ARM.
    const O_NONBLOCK: i32 = 0o4000;
    /// A write that takes longer than this is stuck.
    const WRITE_WAIT: Duration = Duration::from_secs(8);
    /// The nap between two tries while the driver is busy or has nothing.
    const RETRY: Duration = Duration::from_millis(5);

    pub struct UsbBus;

    impl Bus for UsbBus {
        fn find(&mut self) -> Vec<String> {
            find_in(Path::new("/sys/class/usbmisc"))
        }

        fn open(&mut self, path: &str) -> Result<Box<dyn Port>, String> {
            match OpenOptions::new().read(true).write(true).custom_flags(O_NONBLOCK).open(path) {
                Ok(file) => Ok(Box::new(UsbPort(file))),
                Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                    Err(format!("You are not allowed to use the printer ({path}). Install the rule that comes with the app: README.txt says how."))
                }
                Err(e) if e.kind() == ErrorKind::ResourceBusy => Err("Another program is using the printer.".into()),
                Err(e) => Err(format!("The printer could not be opened: {e}")),
            }
        }
    }

    /// Our printers among the ones `usblp` lists in `class`. `lpN/device` is the USB interface; the
    /// device above it carries the ids.
    fn find_in(class: &Path) -> Vec<String> {
        let ours = |entry: &PathBuf| {
            let Some(device) = entry.join("device").canonicalize().ok().and_then(|i| i.parent().map(Path::to_path_buf)) else { return false };
            let says = |file: &str, id: &str| std::fs::read_to_string(device.join(file)).is_ok_and(|t| t.trim().eq_ignore_ascii_case(id));
            says("idVendor", VENDOR) && says("idProduct", PRODUCT)
        };
        let Ok(entries) = std::fs::read_dir(class) else { return Vec::new() };
        let mut found: Vec<String> = entries
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(ours)
            .filter_map(|p| p.file_name()?.to_str().filter(|n| n.starts_with("lp")).map(|n| format!("/dev/usb/{n}")))
            .collect();
        found.sort();
        found
    }

    struct UsbPort(File);

    impl Port for UsbPort {
        fn write(&mut self, data: &[u8]) -> Result<(), String> {
            let until = Instant::now() + WRITE_WAIT;
            let mut sent = 0;
            while sent < data.len() {
                match self.0.write(&data[sent..]) {
                    Ok(n) if n > 0 => sent += n,
                    // The driver is still handing over the write before this one.
                    Ok(_) => std::thread::sleep(RETRY),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(RETRY),
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(e) => return Err(format!("Sending to the printer failed: {e}")),
                }
                if sent < data.len() && Instant::now() >= until {
                    return Err("The printer stopped taking data.".into());
                }
            }
            Ok(())
        }

        fn read(&mut self, wait: Duration) -> Result<Vec<u8>, String> {
            let until = Instant::now() + wait;
            let mut buffer = vec![0u8; 512];
            loop {
                match self.0.read(&mut buffer) {
                    Ok(got) if got > 0 => {
                        buffer.truncate(got);
                        return Ok(buffer);
                    }
                    // Nothing yet: an empty packet, or none at all.
                    Ok(_) => {}
                    Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                    Err(e) => return Err(format!("Reading from the printer failed: {e}")),
                }
                if Instant::now() >= until {
                    return Ok(Vec::new());
                }
                std::thread::sleep(RETRY);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use std::os::fd::OwnedFd;
        use std::os::unix::fs::symlink;
        use std::os::unix::net::UnixStream;

        use super::*;

        #[test]
        fn only_the_tronic_is_ours() {
            let root = std::env::temp_dir().join(format!("tronic-usb-test-{}", std::process::id()));
            let class = root.join("class");
            std::fs::create_dir_all(&class).unwrap();
            for (name, vendor, product) in [("lp0", "04b8", "0020"), ("lp1", "09c7", "0020"), ("lp2", "09c7", "0021")] {
                let interface = root.join(format!("usb-{name}")).join("1-2:1.0");
                std::fs::create_dir_all(&interface).unwrap();
                std::fs::write(interface.parent().unwrap().join("idVendor"), format!("{vendor}\n")).unwrap();
                std::fs::write(interface.parent().unwrap().join("idProduct"), format!("{product}\n")).unwrap();
                std::fs::create_dir_all(class.join(name)).unwrap();
                symlink(&interface, class.join(name).join("device")).unwrap();
            }
            let found = find_in(&class);
            let nowhere = find_in(&root.join("missing"));
            std::fs::remove_dir_all(&root).unwrap();
            assert_eq!(found, ["/dev/usb/lp1"]);
            assert!(nowhere.is_empty(), "no printer driver loaded: no printer");
        }

        #[test]
        fn a_port_sends_everything_waits_for_answers_and_notices_a_gone_printer() {
            let (ours, mut theirs) = UnixStream::pair().unwrap();
            ours.set_nonblocking(true).unwrap();
            let mut port = UsbPort(File::from(OwnedFd::from(ours)));
            assert_eq!(port.read(Duration::from_millis(20)).unwrap(), b"", "no answer is not an error");

            // More than fits at once: the other side reads slowly.
            let data = vec![7u8; 1 << 20];
            let size = data.len();
            let reader = std::thread::spawn(move || {
                let mut got = vec![0u8; size];
                theirs.read_exact(&mut got).unwrap();
                theirs.write_all(b"OK").unwrap();
                (theirs, got)
            });
            port.write(&data).unwrap();
            assert_eq!(port.read(Duration::from_secs(5)).unwrap(), b"OK");
            let (theirs, got) = reader.join().unwrap();
            assert!(got == data);

            drop(theirs);
            assert!(port.write(b"x").is_err());
        }
    }
}

/// A pretend printer that burns lines at the real speed, for `TRONIC_FAKE_PRINTER` and the tests.
pub mod fake {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use super::{Bus, Clock, LINES_PER_SECOND, Port, burn_time};
    use crate::protocol;

    const PATH: &str = "pretend printer";

    // Several of these are knobs and eyes for the tests only.
    #[cfg_attr(not(test), allow(dead_code))]
    pub struct Printer {
        clock: Rc<dyn Clock>,
        /// It is on the bus from this moment on...
        pub appears_at: Duration,
        /// ...unless it is unplugged.
        pub unplugged: bool,
        /// Unplug it once this many raster bands have been received.
        pub dies_after_bands: Option<usize>,
        /// State bits it reports on top of "printing".
        pub state: u8,
        pub battery: u8,
        /// It takes data but answers nothing.
        pub mute: bool,
        /// Keep every write in `log` (off in the app, where it would only grow).
        pub record: bool,
        pub log: Vec<(Duration, Vec<u8>)>,
        pub opened: usize,
        pub open_now: usize,
        bands: usize,
        /// When the lines received so far will all be on paper.
        busy_until: Duration,
        answer: Vec<u8>,
    }

    pub type Shared = Rc<RefCell<Printer>>;

    pub fn printer(clock: Rc<dyn Clock>) -> (FakeBus, Shared) {
        let printer = Rc::new(RefCell::new(Printer {
            clock,
            appears_at: Duration::ZERO,
            unplugged: false,
            dies_after_bands: None,
            state: 0,
            battery: 87,
            mute: false,
            record: false,
            log: Vec::new(),
            opened: 0,
            open_now: 0,
            bands: 0,
            busy_until: Duration::ZERO,
            answer: Vec::new(),
        }));
        (FakeBus(printer.clone()), printer)
    }

    impl Printer {
        fn present(&self) -> bool {
            !self.unplugged && self.clock.now() >= self.appears_at
        }

        fn burn(&mut self, time: Duration) {
            self.busy_until = self.busy_until.max(self.clock.now()) + time;
        }

        fn take(&mut self, data: &[u8]) {
            if self.record {
                self.log.push((self.clock.now(), data.to_vec()));
            }
            if protocol::is_band(data) {
                self.bands += 1;
                self.burn(burn_time(data));
                if self.dies_after_bands.is_some_and(|n| self.bands >= n) {
                    self.unplugged = true;
                }
            } else if let [0x1B, 0x4A, dots] = data {
                self.burn(Duration::from_secs_f64(f64::from(*dots) / LINES_PER_SECOND));
            } else if !self.mute {
                let printing = u8::from(self.busy_until > self.clock.now());
                if data == protocol::QUERY_STATE {
                    self.answer = vec![self.state | printing];
                } else if data == protocol::QUERY_BATTERY {
                    self.answer = vec![0, self.battery];
                } else if data == protocol::QUERY_MODEL {
                    self.answer = b"A2Y".to_vec();
                } else if data == protocol::QUERY_FIRMWARE {
                    self.answer = b"V1.06LY".to_vec();
                }
            }
        }
    }

    pub struct FakeBus(Shared);

    impl Bus for FakeBus {
        fn find(&mut self) -> Vec<String> {
            if self.0.borrow().present() { vec![PATH.into()] } else { Vec::new() }
        }

        fn open(&mut self, _path: &str) -> Result<Box<dyn Port>, String> {
            let mut printer = self.0.borrow_mut();
            if !printer.present() {
                return Err("The printer could not be opened.".into());
            }
            printer.opened += 1;
            printer.open_now += 1;
            Ok(Box::new(FakePort(self.0.clone())))
        }
    }

    struct FakePort(Shared);

    impl Drop for FakePort {
        fn drop(&mut self) {
            self.0.borrow_mut().open_now -= 1;
        }
    }

    impl Port for FakePort {
        fn write(&mut self, data: &[u8]) -> Result<(), String> {
            let mut printer = self.0.borrow_mut();
            if !printer.present() {
                return Err("Sending to the printer failed.".into());
            }
            printer.take(data);
            Ok(())
        }

        fn read(&mut self, wait: Duration) -> Result<Vec<u8>, String> {
            let (answer, clock) = {
                let mut printer = self.0.borrow_mut();
                if !printer.present() {
                    return Err("Reading from the printer failed.".into());
                }
                (std::mem::take(&mut printer.answer), printer.clock.clone())
            };
            if answer.is_empty() {
                clock.sleep(wait);
            }
            Ok(answer)
        }
    }
}

/// A worker on a pretend printer and a clock that only moves when somebody sleeps: a whole ticket
/// prints in no time. Shared with the tests of the MCP server.
#[cfg(test)]
pub mod rig {
    use std::cell::Cell;

    use super::*;

    #[derive(Default)]
    pub struct FakeClock(Cell<Duration>);

    impl Clock for FakeClock {
        fn now(&self) -> Duration {
            self.0.get()
        }

        fn sleep(&self, time: Duration) {
            self.0.set(self.0.get() + time);
        }
    }

    pub struct Rig {
        pub worker: Worker,
        pub printer: fake::Shared,
        pub clock: Rc<FakeClock>,
        pub cmds: UnboundedSender<Cmd>,
        pub events: Receiver<Event>,
    }

    impl Rig {
        pub fn new() -> Rig {
            let clock = Rc::new(FakeClock::default());
            let (bus, printer) = fake::printer(clock.clone());
            printer.borrow_mut().record = true;
            let (cmds, cmd_rx) = unbounded_channel();
            let (event_tx, events) = channel();
            let worker = Worker::new(Box::new(bus), clock.clone(), cmd_rx, event_tx, std::sync::Arc::new(|| {}));
            Rig { worker, printer, clock, cmds, events }
        }

        /// Run the worker as its thread does, for `time` on the fake clock.
        pub fn run(&mut self, time: Duration) {
            let until = self.clock.now() + time;
            while self.clock.now() < until && self.worker.turn() {
                self.clock.sleep(NAP);
            }
        }

        /// The events so far, as short words.
        pub fn heard(&self) -> Vec<String> {
            self.events
                .try_iter()
                .filter_map(|e| match e {
                    Event::Connected(_) => Some("connected".to_string()),
                    Event::Disconnected => Some("disconnected".to_string()),
                    Event::PrintDone => Some("done".to_string()),
                    Event::Error(e) => Some(format!("error: {e}")),
                    Event::Info(_) | Event::Progress(_) => None,
                })
                .collect()
        }

        /// What the printer received since the last call.
        pub fn received(&self) -> Vec<(Duration, Vec<u8>)> {
            std::mem::take(&mut self.printer.borrow_mut().log)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::rig::Rig;
    use super::*;
    use crate::protocol::{Bitmap, Density, TEAR_OFF_DOTS, job_with_feed};

    const SEC: Duration = Duration::from_secs(1);

    fn ticket(height: usize) -> Vec<Vec<u8>> {
        let mut bitmap = Bitmap::blank(height);
        bitmap.set(3, 0);
        job_with_feed(&bitmap, Density::Light, TEAR_OFF_DOTS)
    }

    /// A rig whose printer is there and has already answered every question.
    fn settled() -> Rig {
        let mut rig = Rig::new();
        rig.run(10 * SEC);
        assert_eq!(rig.heard(), ["connected"]);
        rig.received();
        rig
    }

    #[test]
    fn the_printer_is_noticed_when_it_shows_up_and_when_it_leaves() {
        let mut rig = Rig::new();
        rig.printer.borrow_mut().unplugged = true;
        rig.run(5 * SEC);
        assert!(rig.heard().is_empty(), "waiting makes no noise");
        assert_eq!(rig.printer.borrow().opened, 0, "looking does not open anything");
        rig.printer.borrow_mut().unplugged = false;
        rig.run(2 * SEC);
        assert_eq!(rig.heard(), ["connected"], "nobody pressed anything");
        rig.printer.borrow_mut().unplugged = true;
        rig.run(3 * SEC);
        assert_eq!(rig.heard(), ["disconnected"]);
        rig.printer.borrow_mut().unplugged = false;
        rig.run(3 * SEC);
        assert_eq!(rig.heard(), ["connected"], "and back again");
    }

    #[test]
    fn it_introduces_itself_and_is_then_left_alone_for_a_minute() {
        let mut rig = Rig::new();
        rig.run(10 * SEC);
        let info = rig.events.try_iter().filter_map(|e| if let Event::Info(i) = e { Some(i) } else { None }).last().expect("some info");
        let expected = DeviceInfo { model: Some("A2Y".into()), firmware: Some("V1.06LY".into()), battery: Some(87), state: Some(PrinterState(0)) };
        assert_eq!(info, expected);
        let opened = rig.printer.borrow().opened;
        assert_eq!(opened, 4, "one short visit per question");
        assert_eq!(rig.printer.borrow().open_now, 0, "and the door is closed again");
        rig.run(40 * SEC);
        assert_eq!(rig.printer.borrow().opened, opened, "not a word for the rest of the minute");
        rig.run(30 * SEC);
        assert_eq!(rig.printer.borrow().opened, opened + 2, "then the state and the battery");
    }

    #[test]
    fn a_ticket_reaches_the_printer_byte_for_byte_and_in_order() {
        let mut rig = settled();
        let job = ticket(60);
        assert!(rig.cmds.send(Cmd::Print(job.clone())).is_ok());
        rig.run(SEC);
        assert_eq!(rig.heard(), ["done"]);
        let sent: Vec<Vec<u8>> = rig.received().into_iter().map(|(_, c)| c).collect();
        let check = protocol::query_job(&protocol::QUERY_STATE);
        assert_eq!(sent[..4], check[..], "the state is asked first");
        assert_eq!(sent[4..4 + job.len()], job[..], "each command is one write, none is cut up");
        assert_eq!(sent[4 + job.len()..][..4], check[..], "then it is asked whether it is done");
        assert_eq!(rig.printer.borrow().open_now, 0);
    }

    #[test]
    fn the_first_bands_go_at_once_and_the_rest_keep_the_proven_pace() {
        let mut rig = settled();
        assert!(rig.cmds.send(Cmd::Print(ticket(24 * 12))).is_ok());
        rig.run(SEC);
        let at: Vec<Duration> = rig.received().into_iter().filter(|(_, c)| protocol::is_band(c)).map(|(t, _)| t).collect();
        assert_eq!(at.len(), 12);
        assert!(at[..FIRST_BANDS].iter().all(|t| *t == at[0]), "{at:?}");
        for pair in at[FIRST_BANDS - 1..].windows(2) {
            assert!(pair[1] - pair[0] >= BAND_PAUSE, "{at:?}");
        }
    }

    /// When each band of a long ticket made of `dots` was sent.
    fn band_times(dots: u8) -> Vec<Duration> {
        let mut job = ticket(24 * 100);
        for band in job.iter_mut().filter(|c| protocol::is_band(c)) {
            band[protocol::BAND_HEADER..].fill(dots);
        }
        let mut rig = settled();
        assert!(rig.cmds.send(Cmd::Print(job)).is_ok());
        rig.run(SEC);
        assert_eq!(rig.heard(), ["done"]);
        rig.received().into_iter().filter(|(_, c)| protocol::is_band(c)).map(|(t, _)| t).collect()
    }

    #[test]
    fn a_long_ticket_never_piles_up_inside_the_printer_nor_runs_it_dry() {
        for (dots, speed) in [(0x11, LINES_PER_SECOND), (0xFF, DARK_LINES_PER_SECOND)] {
            let at = band_times(dots);
            assert_eq!(at.len(), 100);
            for (i, t) in at.iter().enumerate() {
                let burnt = (*t - at[0]).as_secs_f64() * speed;
                let waiting = (24 * (i + 1)) as f64 - burnt;
                assert!(waiting <= MAX_WAITING_LINES as f64 + 1.0, "{waiting:.0} lines waiting after band {i}");
                assert!(waiting >= 24.0, "dry before band {i}");
            }
        }
    }

    #[test]
    fn copies_wait_for_each_other() {
        let mut rig = settled();
        let one = ticket(48);
        assert!(rig.cmds.send(Cmd::Print([one.clone(), one].concat())).is_ok());
        rig.run(SEC);
        assert_eq!(rig.heard(), ["done"], "one answer for the whole job");
        let log = rig.received();
        let bands: Vec<usize> = log.iter().enumerate().filter(|(_, (_, c))| protocol::is_band(c)).map(|(i, _)| i).collect();
        assert_eq!(bands.len(), 4);
        assert!(log[bands[1]..bands[2]].iter().any(|(_, c)| c.as_slice() == protocol::QUERY_STATE), "the first copy is finished before the second starts");
    }

    #[test]
    fn a_printer_with_a_problem_gets_no_ticket() {
        for (state, word) in [(0b0000_0010, "lid"), (0b0000_0100, "paper"), (0b0001_0000, "hot"), (0b0100_0000, "hot")] {
            let mut rig = settled();
            rig.printer.borrow_mut().state = state;
            assert!(rig.cmds.send(Cmd::Print(ticket(48))).is_ok());
            rig.run(SEC);
            let heard = rig.heard();
            assert!(heard.len() == 1 && heard[0].starts_with("error") && heard[0].contains(word), "{state:#b}: {heard:?}");
            assert!(!rig.received().iter().any(|(_, c)| protocol::is_band(c)), "{state:#b}: nothing was printed");
        }
        // A low battery or a charging one is no reason to refuse.
        let mut rig = settled();
        rig.printer.borrow_mut().state = 0b0010_1000;
        assert!(rig.cmds.send(Cmd::Print(ticket(48))).is_ok());
        rig.run(SEC);
        assert_eq!(rig.heard(), ["done"]);
    }

    #[test]
    fn a_printer_that_does_not_answer_gets_no_ticket_either() {
        let mut rig = settled();
        rig.printer.borrow_mut().mute = true;
        assert!(rig.cmds.send(Cmd::Print(ticket(48))).is_ok());
        rig.run(SEC);
        assert!(rig.heard()[0].contains("does not answer"));
        assert!(!rig.received().iter().any(|(_, c)| protocol::is_band(c)));
    }

    #[test]
    fn unplugged_half_way_is_an_error_and_nothing_is_printed_again() {
        let mut rig = settled();
        rig.printer.borrow_mut().dies_after_bands = Some(3);
        assert!(rig.cmds.send(Cmd::Print(ticket(24 * 10))).is_ok());
        rig.run(2 * SEC);
        let heard = rig.heard();
        assert_eq!(heard.len(), 2, "{heard:?}");
        assert_eq!(heard[0], "disconnected");
        assert!(heard[1].contains("went away while printing"), "{heard:?}");
        rig.received();
        {
            let mut printer = rig.printer.borrow_mut();
            printer.dies_after_bands = None;
            printer.unplugged = false;
        }
        rig.run(20 * SEC);
        assert_eq!(rig.heard(), ["connected"]);
        assert!(!rig.received().iter().any(|(_, c)| protocol::is_band(c)), "the lost ticket stays lost");
    }

    #[test]
    fn a_print_without_a_printer_fails_at_once_and_is_forgotten() {
        let mut rig = Rig::new();
        rig.printer.borrow_mut().unplugged = true;
        assert!(rig.cmds.send(Cmd::Print(ticket(48))).is_ok());
        let before = rig.clock.now();
        assert!(rig.worker.turn());
        assert_eq!(rig.clock.now(), before, "no waiting");
        assert_eq!(rig.heard(), [format!("error: {NOT_THERE}")]);
        rig.printer.borrow_mut().unplugged = false;
        rig.run(20 * SEC);
        assert_eq!(rig.heard(), ["connected"]);
        assert!(!rig.received().iter().any(|(_, c)| protocol::is_band(c)));
    }

    #[test]
    fn unknown_and_forbidden_commands_never_reach_the_cable() {
        for bad in [vec![0x10, 0xFF, 0x04], vec![0x10, 0xFF, 0xE0, 0x01], vec![0x10, 0xFF, 0x12, 0x00, 0x0A], vec![0x1B, 0x40]] {
            let mut rig = settled();
            let mut job = ticket(24);
            job.insert(2, bad.clone());
            assert!(rig.cmds.send(Cmd::Print(job)).is_ok());
            rig.run(SEC);
            assert!(rig.heard()[0].contains("Refused"), "{bad:02X?}");
            assert!(rig.received().is_empty(), "{bad:02X?}: not even the start of the job");
        }
    }

    #[test]
    fn the_worker_stops_when_the_app_is_gone() {
        let mut rig = Rig::new();
        let (other, _) = unbounded_channel();
        drop(std::mem::replace(&mut rig.cmds, other));
        assert!(!rig.worker.turn());
    }
}
