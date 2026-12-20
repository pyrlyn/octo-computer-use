use octo_core::session::*;
use octo_uia::{Worker, native};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HANDLE, System::StationsAndDesktops::*,
    UI::WindowsAndMessaging::GetForegroundWindow,
};

fn unlocked() -> bool {
    // SAFETY: query only the input desktop name, on a live read-only handle.
    unsafe {
        let Ok(desktop) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS)
        else {
            return false;
        };
        let mut name = [0u16; 64];
        let result = GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            size_of_val(&name) as u32,
            None,
        );
        let _ = CloseDesktop(desktop);
        result.is_ok()
            && String::from_utf16_lossy(&name)
                .trim_end_matches('\0')
                .eq_ignore_ascii_case("Default")
    }
}

pub struct Fixture {
    child: Arc<Mutex<Child>>,
    input: ChildStdin,
    output: mpsc::Receiver<String>,
    hwnd: isize,
    pid: u32,
}

impl Fixture {
    pub fn start(mode: &str) -> Self {
        assert!(unlocked(), "unlocked guest required");
        let path = std::env::current_exe()
            .unwrap()
            .with_file_name("octo-fixture.exe");
        let mut child = Command::new(path)
            .arg(mode)
            .creation_flags(0x08000000) // CREATE_NO_WINDOW for the console only
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let reader = BufReader::new(child.stdout.take().unwrap());
        let (send, output) = mpsc::sync_channel(8);
        std::thread::spawn(move || {
            for line in reader.lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let mut app = Self {
            pid: child.id(),
            hwnd: 0,
            input: child.stdin.take().unwrap(),
            child: Arc::new(Mutex::new(child)),
            output,
        };
        let line = app.line();
        let (pid, hwnd) = line.split_once(' ').unwrap();
        assert_eq!(pid.parse::<u32>().unwrap(), app.pid);
        app.hwnd = isize::from_str_radix(hwnd.trim_start_matches("0x"), 16).unwrap();
        assert_ne!(app.hwnd, 0);
        let limit = Instant::now() + Duration::from_secs(3);
        // SAFETY: compare handles only. Neither the test nor the provider sets focus.
        while unsafe { GetForegroundWindow() }.0 as isize != app.hwnd {
            assert!(Instant::now() < limit, "guest did not receive foreground");
            std::thread::sleep(Duration::from_millis(25));
        }
        app
    }

    pub fn session(&self, input: Decision) -> (Engine<Worker>, String) {
        self.bind(self.pid, input)
    }

    pub fn reject_wrong_owner(&self) {
        let (mut engine, session_id) = self.bind(std::process::id(), Decision::Allow);
        assert_eq!(
            engine.execute(Request::Observe { session_id }).status,
            Status::TargetChanged
        );
    }

    fn bind(&self, pid: u32, input: Decision) -> (Engine<Worker>, String) {
        let child = self.child.clone();
        let policy = Policy {
            enabled: true,
            observe: Decision::Allow,
            input,
            ttl: Duration::from_secs(30),
            ..Policy::default()
        };
        let (mut engine, target) = native::session(self.hwnd, pid, policy, move || {
            unlocked() && matches!(child.lock().unwrap().try_wait(), Ok(None))
        })
        .unwrap();
        let reply = engine.execute(Request::Open { target });
        (engine, reply.session_id.unwrap())
    }

    pub fn line(&self) -> String {
        self.output
            .recv_timeout(Duration::from_secs(5))
            .expect("fixture response")
    }

    pub fn query(&mut self, command: u8) -> String {
        self.input.write_all(&[command]).unwrap();
        self.line()
    }

    pub fn still_blocked(&self) -> bool {
        matches!(self.output.try_recv(), Err(mpsc::TryRecvError::Empty))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let mut process = self.child.lock().unwrap();
        let _ = process.kill();
        let _ = process.wait();
    }
}
