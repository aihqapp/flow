//! Exercise the production reader, request framing, state monitor, adapter and
//! policy boundary. The peer emulates CDP over a private socket. No executable,
//! display, network, account, user input or real website is involved.
use super::*;
use crate::computer::browser::pipe::Pipe;
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    sync::{Mutex, atomic::Ordering},
    thread::JoinHandle,
};

const DEST: &str = "https://example.org/guide";
const POST: &str = "POST https://example.org/save · subject";

#[derive(Default)]
struct Site {
    methods: Vec<Value>,
    draft: String,
    submitted: Option<String>,
    forged_response: bool,
    document_response: Option<Value>,
    cancel_after: Option<(&'static str, Arc<AtomicBool>)>,
    bitmap_painted: bool,
    stray_pixel: bool,
    navigations: usize,
    scroll: i64,
    attempted: Vec<String>,
    before_reply: Vec<Value>,
    paused_reply: Option<(Arc<AtomicBool>, std::sync::mpsc::Receiver<()>)>,
    hidden: bool,
    blocked: bool,
    stale: bool,
    lost: bool,
    bad_session: bool,
    unlabeled: bool,
    capture_allowed: bool,
    captures: usize,
    redirect_after_capture: bool,
    snapshot_overrides: Value,
}

impl Site {
    fn url(&self) -> &'static str {
        if self.navigations > 0 {
            DEST
        } else {
            "about:blank"
        }
    }

    fn snapshot(&self) -> Value {
        let rows = if self.navigations == 0 {
            vec![
                json!({"ref":"1","parent":"3","role":"link","name":if self.unlabeled{""}else{"Guide"},
                "within":"Help","destination":if self.redirect_after_capture && self.captures>0 {"https://example.org/moved"}else{DEST},"enabled":true,"hit":true,"bounds":[10,20,120,30]}),
            ]
        } else {
            vec![
                json!({"ref":"2","parent":"4","role":"switch","name":"Hints","value":"off",
                    "within":"Help","enabled":true,"hit":true}),
                json!({"ref":"3","parent":"4","role":"button","name":"Next","within":"Help",
                    "form":DEST,"submitter":true,"enabled":true,"hit":true}),
                json!({"ref":"4","parent":"5","role":"field","name":"Title","within":"Help",
                    "form":DEST,"enabled":true,"hit":true}),
                json!({"ref":"5","parent":"5","role":"canvas","name":"Chart","within":"Help",
                    "enabled":true,"hit":true}),
            ]
        };
        let mut snapshot = json!({"root":"0","url":self.url(),"title":"Reference","text":"Public body",
            "visible":!self.hidden,"blocked":self.blocked,"scroll":self.scroll,
            "selection":"","tables":"","outline":rows,"clipSafe":self.capture_allowed,"projection":[0,0,1280,900,1,1]});
        if let Some(changes) = self.snapshot_overrides.as_object() {
            snapshot.as_object_mut().unwrap().extend(changes.clone());
        }
        snapshot
    }

    fn respond(&mut self, request: &Value) -> Value {
        self.methods.push(request.clone());
        let p = &request["params"];
        match request["method"].as_str().unwrap() {
            "Target.getTargets" => {
                json!({"targetInfos":[{"type":"page","targetId":"T","url":self.url(),"title":"Reference"}]})
            }
            "Target.attachToTarget" => json!({"sessionId":"S"}),
            "Page.getFrameTree" => {
                json!({"frameTree":{"frame":{"id":"F","url":self.url(),"loaderId":self.navigations.to_string()}}})
            }
            "Target.setDiscoverTargets" | "Page.enable" | "Runtime.enable" | "Network.enable" => {
                json!({})
            }
            "Page.createIsolatedWorld" => json!({"executionContextId":self.navigations + 1}),
            "Page.captureScreenshot" => {
                if self.snapshot_overrides["drawing"]["bitmap"] == true {
                    assert!(self.capture_allowed);
                    assert_eq!(
                        p["clip"],
                        json!({"x":13,"y":21,"width":150,"height":180,"scale":1})
                    );
                    assert_eq!(p["captureBeyondViewport"], false);
                    self.captures += 1;
                    return json!({"data":bitmap_png(self.bitmap_painted)});
                }
                assert!(self.capture_allowed && self.unlabeled);
                assert_eq!(
                    p["clip"],
                    json!({"x":10.0,"y":20.0,"width":120,"height":30,"scale":1})
                );
                assert_eq!(p["captureBeyondViewport"], false);
                self.captures += 1;
                // Synthetic header for the fixture recognizer only.
                json!({"data":STANDARD.encode(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x78\0\0\0\x1e")})
            }
            "Runtime.evaluate" => {
                assert_eq!(p["contextId"], self.navigations + 1);
                let expression = p["expression"].as_str().unwrap();
                let args = expression
                    .strip_prefix(include_str!("../dom.js"))
                    .unwrap()
                    .strip_prefix('(')
                    .unwrap()
                    .strip_suffix(')')
                    .unwrap();
                let editor = args
                    .strip_suffix(include_str!("../vector.js"))
                    .map(|rest| rest.strip_suffix(", ").unwrap());
                let args = editor
                    .map(|v| v.strip_suffix(", null").unwrap_or(v))
                    .unwrap_or(args);
                let clip = args
                    .strip_suffix(include_str!("../clip.js"))
                    .map(|rest| rest.strip_suffix(", ").unwrap());
                let args = clip
                    .or_else(|| editor.map(|_| args))
                    .map(|v| v.strip_suffix(", null").unwrap_or(v))
                    .unwrap_or(args);
                let forms = args
                    .strip_suffix(include_str!("../forms.js"))
                    .map(|rest| rest.strip_suffix(", ").unwrap());
                let args = forms
                    .unwrap_or(args)
                    .strip_suffix(include_str!("../guard.js"))
                    .unwrap()
                    .strip_suffix(", ")
                    .unwrap();
                let cmd: Value = serde_json::from_str(args).unwrap();
                let op = cmd["op"].as_str().unwrap();
                assert_eq!(
                    clip.is_some(),
                    cmd["inspectLinks"].is_string() || cmd["visual"] == true
                );
                if op == "observe" {
                    let mut snap = self.snapshot();
                    if cmd["inspectBitmap"] == "verify" {
                        assert!(self.capture_allowed && cmd["raster"] == true);
                        let mut bits = vec![0u8; (150usize * 180).div_ceil(8)];
                        if self.bitmap_painted {
                            for i in 0..=80 {
                                for k in [
                                    50 * 150 + 35 + i,
                                    130 * 150 + 35 + i,
                                    (50 + i) * 150 + 35,
                                    (50 + i) * 150 + 115,
                                ] {
                                    bits[k / 8] |= 1 << (k % 8);
                                }
                            }
                        }
                        if self.stray_pixel {
                            bits[0] = 1;
                        }
                        snap["bitmapMask"] = json!(STANDARD.encode(bits));
                    }
                    if clip.is_none() {
                        snap["clipSafe"] = json!(false);
                    }
                    if forms.is_some() && self.navigations > 0 {
                        let rows = snap["outline"].as_array_mut().unwrap();
                        rows.push(json!({"ref":"draft:4","parent":"5","within":"Help","name":"Title",
                            "role":"draft","value":self.draft,"enabled":true,"hit":true,"destination":""}));
                        rows.push(json!({"ref":"submission:4","parent":"5.7","within":"Help","name":"Title",
                            "role":"submission","value":"","enabled":true,"hit":true,"destination":POST}));
                        if let Some(value) = &self.submitted {
                            rows.push(json!({"ref":"confirmation:4","parent":"submission:4","within":"Help",
                                "name":"POST receipt","role":"confirmation","value":value,
                                "enabled":false,"hit":true,"destination":POST}));
                        }
                    }
                    return json!({"result":{"value":snap}});
                }
                self.attempted
                    .push(cmd["phase"].as_str().unwrap_or(op).into());
                assert_eq!(cmd["url"], self.url());
                if self.stale {
                    return json!({"result":{"value":false}});
                }
                match op {
                    "navigate" => {
                        assert_eq!(cmd["destination"], DEST);
                        if !cmd["ref"].is_null() {
                            assert_eq!(cmd["ref"], "1");
                            assert_eq!(cmd["parent"], "3");
                            assert_eq!(cmd["visual"], self.unlabeled);
                        }
                        self.navigations += 1;
                        if let Some(params) = self.document_response.take() {
                            self.before_reply.push(json!({"sessionId":"S","method":"Network.responseReceived","params":params}));
                        }
                        self.before_reply.push(json!({"sessionId":"S","method":"Page.frameNavigated","params":{"frame":{"id":"F","url":DEST}}}));
                    }
                    "scroll" => self.scroll = cmd["y"].as_i64().unwrap(),
                    "draw_rectangle" => {
                        assert!(editor.is_some());
                        assert_eq!(cmd["ref"], "9");
                        assert_eq!(cmd["parent"], "8");
                        assert_eq!(cmd["rect"], json!([48, 71, 80, 80]));
                        if let Some((phase, cancel)) = &self.cancel_after
                            && cmd["phase"] == *phase
                        {
                            cancel.store(true, Ordering::Release);
                        }
                        if cmd["raster"] == true {
                            assert_eq!(cmd["inspectBitmap"], "dispatch");
                            self.bitmap_painted = cmd["phase"] == "pointerup";
                        } else if cmd["phase"] == "pointerup" {
                            self.snapshot_overrides["drawing"]["objects"] =
                                json!([[48, 71, 80, 80]]);
                        }
                    }
                    "draft" => {
                        assert!(forms.is_some());
                        assert_eq!(cmd["ref"], "draft:4");
                        assert_eq!(cmd["parent"], "5");
                        assert_eq!(cmd["destination"], "");
                        self.draft = cmd["value"].as_str().unwrap().into();
                    }
                    "submission" => {
                        assert!(forms.is_some());
                        assert_eq!(p["awaitPromise"], true);
                        assert_eq!(cmd["ref"], "submission:4");
                        assert_eq!(cmd["parent"], "5.7");
                        assert_eq!(cmd["destination"], POST);
                        assert!(self.submitted.is_none());
                        self.submitted = Some(cmd["value"].as_str().unwrap().into());
                        let url = "https://example.org/save";
                        self.before_reply.push(
                            json!({"sessionId":"S","method":"Network.requestWillBeSent",
                            "params":{"frameId":"F","requestId":"12","type":"Fetch",
                                "request":{"method":"POST","url":url,"hasPostData":true}}}),
                        );
                        self.before_reply.push(json!({"sessionId":"S","method":"Network.responseReceived",
                            "params":{"frameId":"F","requestId":"12","type":"Fetch",
                                "response":{"status":201,"url":url,"securityState":"secure","mimeType":"application/json",
                                    "fromServiceWorker":self.forged_response,"fromDiskCache":false}}}));
                    }
                    _ => panic!("unexpected page operation"),
                }
                json!({"result":{"value":true}})
            }
            _ => panic!("unexpected CDP operation"),
        }
    }
}

struct Fixture {
    target: Option<Planned>,
    site: Arc<Mutex<Site>>,
    interrupt: Arc<AtomicBool>,
    events: UnixStream,
    peer: Option<JoinHandle<()>>,
}

impl Fixture {
    fn open() -> Self {
        let (client, server) = UnixStream::pair().unwrap();
        let events = server.try_clone().unwrap();
        let pipe = Pipe::connect(client.try_clone().unwrap(), client).unwrap();
        let site = Arc::new(Mutex::new(Site::default()));
        let state = Arc::clone(&site);
        let peer = thread::spawn(move || {
            let mut input = BufReader::new(server);
            let mut packet = Vec::new();
            while input.read_until(0, &mut packet).unwrap_or_default() > 0 {
                assert_eq!(packet.pop(), Some(0));
                let request: Value = serde_json::from_slice(&packet).unwrap();
                packet.clear();
                let mut site = state.lock().unwrap();
                let mut result = json!({"id":request["id"],"result":site.respond(&request)});
                if site.lost {
                    input.get_ref().shutdown(std::net::Shutdown::Both).unwrap();
                    return;
                }
                if !request["sessionId"].is_null() {
                    result["sessionId"] = if site.bad_session {
                        json!("stale")
                    } else {
                        request["sessionId"].clone()
                    };
                }
                let mut responses = std::mem::take(&mut site.before_reply);
                let pause = site.paused_reply.take();
                drop(site);
                if let Some((stop, release)) = pause {
                    stop.store(true, Ordering::Release);
                    if release.recv_timeout(Duration::from_secs(2)).is_err() {
                        return;
                    }
                }
                responses.push(result);
                for frame in responses {
                    if write!(input.get_mut(), "{frame}\0").is_err() {
                        return;
                    }
                }
            }
        });
        let interrupt = Arc::new(AtomicBool::new(false));
        let target = Planned::start(Browser::connect(pipe).unwrap(), interrupt.clone()).unwrap();
        Self {
            target: Some(target),
            site,
            interrupt,
            events,
            peer: Some(peer),
        }
    }
    fn target(&mut self) -> &mut Planned {
        self.target.as_mut().unwrap()
    }
    fn observe(&mut self) -> Result<Frame> {
        self.target().observe(None, false, deadline())
    }
    fn navigate(&mut self) -> Frame {
        let before = self.observe().unwrap();
        let permit = Permit::fixture(&before, navigation(), None);
        assert_eq!(
            self.target().dispatch(permit).unwrap(),
            Receipt::Acknowledged
        );
        let after = self.observe().unwrap();
        assert_eq!(after.generation, before.generation + 1);
        assert_eq!(after.scope, before.scope);
        assert_eq!(after.url, DEST);
        after
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.target.take();
        self.peer.take().unwrap().join().unwrap();
    }
}

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(2)
}

fn step(op: &str, role: &str, name: &str, proof: &str, value: Option<&str>) -> Step {
    serde_json::from_value(
        json!({"op":op,"target":{"name":name,"role":role},"expect":{"kind":proof},"value":value}),
    )
    .unwrap()
}

fn navigation() -> Step {
    step("navigate", "page", DEST, "destination", Some(DEST))
}

#[test]
fn a14_exact_navigation_rebinds_and_reads_the_new_page() {
    let mut fixture = Fixture::open();
    let frame = fixture.navigate();
    assert_eq!(frame.controls[0].value, "off");
    let read = step("read", "text", "page", "state", None);
    let current = fixture
        .target()
        .observe(Some(&read), true, deadline())
        .unwrap();
    assert_eq!(current.controls.last().unwrap().value, "Public body");
    let mut permit = Permit::fixture(
        &current,
        step("scroll", "page", "viewport", "displacement", Some("160")),
        None,
    );
    permit.ordinal = 2;
    assert_eq!(
        fixture.target().dispatch(permit).unwrap(),
        Receipt::Acknowledged
    );
    assert_eq!(fixture.observe().unwrap().scroll, 160);
    assert_eq!(
        fixture.site.lock().unwrap().attempted,
        ["navigate", "scroll"]
    );
}

#[test]
fn a15_structured_link_does_not_capture_or_call_page_click_handlers() {
    let mut fixture = Fixture::open();
    let click = step("activate", "link", "Guide", "effect", None);
    let frame = fixture
        .target()
        .observe(Some(&click), true, deadline())
        .unwrap();
    assert_eq!(frame.controls[0].effect, Effect::Navigate);
    let permit = Permit::fixture(&frame, click, Some(frame.controls[0].clone()));
    assert_eq!(
        fixture.target().dispatch(permit).unwrap(),
        Receipt::Acknowledged
    );
    assert_eq!(fixture.observe().unwrap().url, DEST);
    assert_eq!(fixture.site.lock().unwrap().attempted, ["navigate"]);
}

#[test]
fn a08_lost_reply_and_same_turn_rejection_are_distinct_and_not_replayed() {
    for lost in [true, false] {
        let mut fixture = Fixture::open();
        let frame = fixture.observe().unwrap();
        {
            let mut site = fixture.site.lock().unwrap();
            site.stale = !lost;
            site.lost = lost;
        }
        let permit = Permit::fixture(&frame, navigation(), None);
        let expected = if lost {
            Receipt::PossiblySent
        } else {
            Receipt::Rejected
        };
        assert_eq!(fixture.target().dispatch(permit).unwrap(), expected);
        assert!(fixture.observe().is_err());
        assert_eq!(fixture.site.lock().unwrap().attempted, ["navigate"]);
    }
}

#[test]
fn a10_stale_revoked_and_expired_permits_never_send_input() {
    for case in 0..4 {
        let mut fixture = Fixture::open();
        let frame = fixture.observe().unwrap();
        let mut permit = Permit::fixture(&frame, navigation(), None);
        match case {
            0 => permit.generation += 1,
            1 => permit.deadline = Instant::now(),
            2 => permit.scope = "Other".into(),
            _ => fixture.interrupt.store(true, Ordering::Release),
        }
        assert!(fixture.target().dispatch(permit).is_err());
        assert!(fixture.site.lock().unwrap().attempted.is_empty());
    }
}

#[test]
fn a16_deny_hidden_protected_and_uninspectable_crops_before_capture() {
    for case in 0..3 {
        let mut fixture = Fixture::open();
        {
            let mut site = fixture.site.lock().unwrap();
            site.hidden = case == 0;
            site.blocked = case == 1;
            site.unlabeled = case == 2;
        }
        let click = step("activate", "link", "Guide", "effect", None);
        assert!(
            fixture
                .target()
                .observe(Some(&click), true, deadline())
                .is_err()
        );
        assert!(fixture.site.lock().unwrap().attempted.is_empty());
    }
}

#[test]
fn a23_transient_changes_and_broken_observation_invalidate_future_work() {
    let events = [
        json!({"method":"Page.navigatedWithinDocument","params":{"frameId":"F","url":"https://example.org/other"}}),
        json!({"method":"Runtime.executionContextDestroyed","params":{"executionContextId":1}}),
        json!({"method":"Target.targetCreated","params":{"targetInfo":{"type":"page","targetId":"Other"}}}),
        json!({"method":"Page.frameNavigated","params":{"frame":{"id":"F","url":"about:blank"}}}),
        json!({"method":"Network.requestWillBeSent","params":{"frameId":"F","type":"Document","redirectResponse":{}}}),
    ];
    for mut event in events {
        let mut fixture = Fixture::open();
        fixture.observe().unwrap();
        event["sessionId"] = json!("S");
        fixture.site.lock().unwrap().before_reply = vec![
            event,
            json!({"sessionId":"S","method":"Page.navigatedWithinDocument","params":{"frameId":"F","url":"about:blank"}}),
        ];
        assert!(fixture.observe().is_err());
        assert!(fixture.observe().is_err());
        assert!(fixture.site.lock().unwrap().attempted.is_empty());
    }
    let mut fixture = Fixture::open();
    fixture.site.lock().unwrap().bad_session = true;
    assert!(fixture.observe().is_err());
}

#[test]
fn a24_a26_opaque_buttons_canvas_and_auto_submitting_edits_are_withheld() {
    let mut fixture = Fixture::open();
    fixture.navigate();
    for (index, action) in [
        (1, step("activate", "button", "Next", "effect", None)),
        (
            2,
            step("set_text", "field", "Title", "value_equals", Some("draft")),
        ),
        (
            3,
            step("draw_rectangle", "canvas", "Chart", "rectangle_at", None),
        ),
    ] {
        let frame = fixture.observe().unwrap();
        let permit = Permit::fixture(&frame, action, Some(frame.controls[index].clone()));
        assert!(fixture.target().dispatch(permit).is_err());
    }
    assert_eq!(fixture.site.lock().unwrap().attempted, ["navigate"]);
}

#[test]
fn a19_crop_limits_accept_equal_display_scales_and_reject_distortion() {
    let mut image = *b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\0\0\0\0\0";
    for (width, height, valid) in [
        (120i32, 30i32, true),
        (240, 60, true),
        (120, 60, false),
        (120, 0, false),
        (8192, 2048, false),
    ] {
        image[16..20].copy_from_slice(&width.to_be_bytes());
        image[20..24].copy_from_slice(&height.to_be_bytes());
        assert_eq!(validate_crop(&image, 120, 30).is_ok(), valid);
    }
    assert!(validate_crop(&image[..23], 120, 30).is_err());
}

#[test]
fn a14_redirect_during_expected_navigation_never_binds_a_new_page() {
    let mut fixture = Fixture::open();
    let frame = fixture.observe().unwrap();
    fixture.site.lock().unwrap().before_reply.push(json!({
        "sessionId":"S","method":"Network.requestWillBeSent",
        "params":{"type":"Document","frameId":"F","redirectResponse":{"status":302},"request":{"url":DEST}}
    }));
    let permit = Permit::fixture(&frame, navigation(), None);
    assert_eq!(
        fixture.target().dispatch(permit).unwrap(),
        Receipt::PossiblySent
    );
    assert!(fixture.observe().is_err());
    assert_eq!(fixture.site.lock().unwrap().attempted, ["navigate"]);
}

#[test]
fn a23_observer_revokes_between_final_observation_and_dispatch_with_no_new_call() {
    for event in [
        json!({"method":"Page.navigatedWithinDocument","params":{"frameId":"F","url":DEST}}),
        json!({"method":"Page.frameDetached","params":{"frameId":"F"}}),
        json!({"method":"Runtime.executionContextDestroyed","params":{"executionContextId":1}}),
        json!({"method":"Target.targetCreated","params":{"targetInfo":{"type":"page","targetId":"Other"}}}),
    ] {
        let mut fixture = Fixture::open();
        let frame = fixture.observe().unwrap();
        let permit = Permit::fixture(&frame, navigation(), None);
        let monitor = fixture.target().browser.pipe.lifecycle.clone();
        let mut notice = event;
        notice["sessionId"] = json!("S");
        // No request is in flight. The reader must act on the notification
        // before a command could cause the next response.
        write!(fixture.events, "{notice}\0").unwrap();
        let until = deadline();
        while monitor.ready().is_ok() {
            assert!(Instant::now() < until, "observer was waiting for a request");
            thread::yield_now();
        }
        assert!(fixture.target().dispatch(permit).is_err());
        assert!(fixture.site.lock().unwrap().attempted.is_empty());
    }
}

fn sparse_fixture() -> Fixture {
    let mut fixture = Fixture::open();
    {
        let mut site = fixture.site.lock().unwrap();
        site.unlabeled = true;
        site.capture_allowed = true;
    }
    fixture.target().recognize = |_, _| {
        Ok(vec![crate::visual::Label {
            text: "Guide".into(),
            bounds: [0.1, 0.1, 0.8, 0.8],
            icon: false,
        }])
    };
    fixture
}

#[test]
fn a16_truncated_page_blocks_ocr_even_if_clip_is_marked_safe() {
    let click = step("activate", "link", "Guide", "effect", None);
    for changes in [
        json!({"text":"x".repeat(40_001)}),
        json!({"truncated":true}),
        json!({"oversize":true}),
    ] {
        let mut fixture = sparse_fixture();
        fixture.site.lock().unwrap().snapshot_overrides = changes;
        assert!(
            fixture
                .target()
                .observe(Some(&click), true, deadline())
                .is_err()
        );
        let site = fixture.site.lock().unwrap();
        assert_eq!(site.captures, 0);
        assert!(site.attempted.is_empty());
    }
}

#[test]
fn a18_ambiguous_or_conflicting_descriptors_block_capture() {
    let click = step("activate", "link", "Guide", "effect", None);
    for changes in [
        json!({"ref":""}),
        json!({"form":DEST}),
        json!({"submitter":true}),
        json!({"destination":"file:///guide"}),
        json!({"parent":""}),
    ] {
        let mut fixture = sparse_fixture();
        let mut row = fixture.site.lock().unwrap().snapshot()["outline"][0].clone();
        row.as_object_mut()
            .unwrap()
            .extend(changes.as_object().unwrap().clone());
        fixture.site.lock().unwrap().snapshot_overrides = json!({"outline":[row]});
        assert!(
            fixture
                .target()
                .observe(Some(&click), true, deadline())
                .is_err()
        );
        assert_eq!(fixture.site.lock().unwrap().captures, 0);
    }
    for id in ["1", "2"] {
        let mut fixture = sparse_fixture();
        let row = fixture.site.lock().unwrap().snapshot()["outline"][0].clone();
        let mut duplicate = row.clone();
        duplicate["ref"] = json!(id);
        fixture.site.lock().unwrap().snapshot_overrides = json!({"outline":[row, duplicate]});
        assert!(
            fixture
                .target()
                .observe(Some(&click), true, deadline())
                .is_err()
        );
        assert_eq!(fixture.site.lock().unwrap().captures, 0);
    }
}

#[test]
fn a14_destination_and_public_body_are_separate_evidence() {
    let mut fixture = Fixture::open();
    let frame = fixture.observe().unwrap();
    let mut wrong = navigation();
    wrong.value = Some("https://example.org/other".into());
    assert!(
        fixture
            .target()
            .dispatch(Permit::fixture(&frame, wrong, None))
            .is_err()
    );
    assert!(fixture.site.lock().unwrap().attempted.is_empty());
    fixture.site.lock().unwrap().snapshot_overrides = json!({"outline":[], "text":"Plain\ntext"});
    let destination = fixture.navigate();
    assert_eq!(destination.controls.len(), 1);
    assert_eq!(destination.controls[0].value, "Plain text");
    let read = step("read", "text", "page", "state", None);
    let body = fixture
        .target()
        .observe(Some(&read), true, deadline())
        .unwrap();
    assert_eq!(body.controls, destination.controls);
    fixture.site.lock().unwrap().snapshot_overrides = json!({"outline":[], "text":""});
    assert!(fixture.observe().unwrap().controls.is_empty());
    assert!(
        fixture
            .target()
            .observe(Some(&read), true, deadline())
            .is_err()
    );
}

#[test]
fn a17_sparse_link_needs_fresh_label_and_independent_destination() {
    let mut fixture = sparse_fixture();
    let click = step("activate", "link", "Guide", "effect", None);
    let no_capture = fixture
        .target()
        .observe(Some(&click), false, deadline())
        .unwrap();
    assert!(no_capture.controls[0].name.is_empty());
    assert_eq!(fixture.site.lock().unwrap().captures, 0);
    let before = fixture
        .target()
        .observe(Some(&click), true, deadline())
        .unwrap();
    let link = &before.controls[0];
    assert!(link.visual);
    assert_eq!(link.name, "Guide");
    assert_eq!(link.destination, DEST);
    let checked = fixture
        .target()
        .observe(Some(&click), true, deadline())
        .unwrap();
    assert_eq!(before, checked);
    let permit = Permit::fixture(&checked, click, Some(link.clone()));
    assert_eq!(
        fixture.target().dispatch(permit).unwrap(),
        Receipt::Acknowledged
    );
    assert_eq!(fixture.observe().unwrap().url, DEST);
    let site = fixture.site.lock().unwrap();
    assert_eq!(site.captures, 2);
    assert_eq!(site.attempted, ["navigate"]);
}

#[test]
fn a19_visual_expiry_after_request_construction_prevents_write() {
    let mut fixture = sparse_fixture();
    let click = step("activate", "link", "Guide", "effect", None);
    let frame = fixture
        .target()
        .observe(Some(&click), true, deadline())
        .unwrap();
    let permit = Permit::fixture(&frame, click, Some(frame.controls[0].clone()));
    let request = fixture.target().request(&permit, &frame).unwrap();
    let context = fixture.target().world.as_ref().unwrap().context;
    let calls = fixture.site.lock().unwrap().methods.len();
    fixture.target().vision_time = Some(Instant::now() - Duration::from_millis(101));
    assert!(
        fixture
            .target()
            .evaluate(context, request, Some(&permit), false)
            .is_err()
    );
    let site = fixture.site.lock().unwrap();
    assert_eq!(site.methods.len(), calls);
    assert!(site.attempted.is_empty());
}

#[test]
fn a18_a19_missing_or_stale_sparse_proof_never_navigates() {
    for case in 0..5 {
        let mut fixture = sparse_fixture();
        let mut click = step("activate", "link", "Guide", "effect", None);
        match case {
            0 => fixture.site.lock().unwrap().redirect_after_capture = true,
            1 => fixture.target().recognize = |_, _| Ok(vec![]),
            2 => {
                fixture.target().recognize = |_, _| {
                    Ok(vec![crate::visual::Label {
                        text: "Guide".into(),
                        bounds: [0.1, 0.1, 0.8, 0.8],
                        icon: true,
                    }])
                }
            }
            3 => click.target.within = Some("Wrong group".into()),
            _ => {
                let frame = fixture
                    .target()
                    .observe(Some(&click), true, deadline())
                    .unwrap();
                fixture.target().vision_time = Some(Instant::now() - Duration::from_millis(101));
                let permit = Permit::fixture(&frame, click, Some(frame.controls[0].clone()));
                assert!(fixture.target().dispatch(permit).is_err());
                assert!(fixture.site.lock().unwrap().attempted.is_empty());
                continue;
            }
        }
        assert!(
            fixture
                .target()
                .observe(Some(&click), true, deadline())
                .is_err()
        );
        let site = fixture.site.lock().unwrap();
        assert!(site.attempted.is_empty());
        if case == 3 {
            assert_eq!(site.captures, 0);
        }
    }
}

#[test]
fn a10_resume_retires_exactly_one_delayed_observation_before_fresh_reads() {
    for problem in ["none", "wrong-session", "lost-document"] {
        let mut fixture = Fixture::open();
        fixture.navigate();
        let (release, wait) = std::sync::mpsc::channel();
        {
            let mut site = fixture.site.lock().unwrap();
            site.paused_reply = Some((fixture.interrupt.clone(), wait));
            site.bad_session = problem == "wrong-session";
            if problem == "lost-document" {
                site.before_reply.push(json!({"sessionId":"S","method":"Runtime.executionContextsCleared","params":{}}));
            }
        }
        assert!(fixture.observe().is_err());
        {
            let mut site = fixture.site.lock().unwrap();
            site.bad_session = false;
            site.scroll = 42;
        }
        release.send(()).unwrap();
        let resumed = fixture.target().resume(Arc::new(AtomicBool::new(false)));
        if problem == "none" {
            resumed.unwrap();
            assert_eq!(fixture.observe().unwrap().scroll, 42);
        } else {
            assert!(resumed.is_err());
            assert!(fixture.observe().is_err());
        }
        assert_eq!(fixture.site.lock().unwrap().attempted, ["navigate"]);
    }
}

#[test]
fn a10_a14_resume_requires_same_browser_observer_and_fresh_permit() {
    let mut fixture = Fixture::open();
    let arrived = fixture.navigate();
    let mut old = Permit::fixture(
        &arrived,
        step("scroll", "page", "viewport", "displacement", Some("10")),
        None,
    );
    old.interrupt = fixture.interrupt.clone();
    old.ordinal = 2;
    let fresh = Arc::new(AtomicBool::new(false));
    assert!(fixture.target().resume(fresh.clone()).is_err());
    fixture.interrupt.store(true, Ordering::Release);
    fixture.target().resume(fresh.clone()).unwrap();
    assert_eq!(fixture.observe().unwrap(), arrived);
    assert!(fixture.target().dispatch(old).is_err());
    let mut next = Permit::fixture(
        &arrived,
        step("scroll", "page", "viewport", "displacement", Some("10")),
        None,
    );
    next.interrupt = fresh.clone();
    next.revision = 2;
    next.ordinal = 2;
    assert_eq!(
        fixture.target().dispatch(next).unwrap(),
        Receipt::Acknowledged
    );
    assert_eq!(fixture.observe().unwrap().scroll, 10);
    assert_eq!(
        fixture.site.lock().unwrap().attempted,
        ["navigate", "scroll"]
    );

    // The observer survives the pause, including any A -> B -> A transition.
    fresh.store(true, Ordering::Release);
    let monitor = fixture.target().browser.pipe.lifecycle.clone();
    for url in ["https://example.org/other", DEST] {
        monitor.event(&json!({"method":"Page.navigatedWithinDocument","sessionId":"S","params":{"frameId":"F","url":url}}));
    }
    assert!(
        fixture
            .target()
            .resume(Arc::new(AtomicBool::new(false)))
            .is_err()
    );
    assert!(fixture.observe().is_err());
}

#[test]
fn a15_named_navigation_has_identical_cdp_commands_with_visual_enabled() {
    let trace = |vision| {
        let mut fixture = Fixture::open();
        let step = navigation();
        let frame = fixture
            .target()
            .observe(Some(&step), vision, deadline())
            .unwrap();
        let permit = Permit::fixture(&frame, step.clone(), None);
        assert_eq!(
            fixture.target().dispatch(permit).unwrap(),
            Receipt::Acknowledged
        );
        let after = fixture
            .target()
            .observe(Some(&step), vision, deadline())
            .unwrap();
        assert_eq!(after.url, DEST);
        let site = fixture.site.lock().unwrap();
        assert_eq!(site.captures, 0);
        site.methods.clone()
    };
    assert_eq!(trace(true), trace(false));
}

#[test]
fn a26_draft_is_local_and_submission_needs_independent_response_evidence() {
    for forged in [false, true] {
        let mut fixture = Fixture::open();
        fixture.navigate();
        let value = "Review & test";
        for (ordinal, role, effect, destination) in [
            (2, "draft", Effect::Draft, ""),
            (3, "submission", Effect::Submit, POST),
        ] {
            let (proof, invalid) = if role == "draft" {
                ("value_equals", "confirmation")
            } else {
                ("confirmation", "value_equals")
            };
            let edit = step("set_text", role, "Title", proof, Some(value));
            assert!(fixture.target().supports(&edit));
            assert!(!fixture.target().supports(&step(
                "set_text",
                role,
                "Title",
                invalid,
                Some(value)
            )));
            let frame = fixture
                .target()
                .observe(Some(&edit), true, deadline())
                .unwrap();
            let control = frame.controls.iter().find(|c| c.role == role).unwrap();
            assert_eq!(control.effect, effect);
            assert_eq!(control.destination, destination);
            assert!(control.enabled);
            let mut permit = Permit::fixture(&frame, edit.clone(), Some(control.clone()));
            permit.ordinal = ordinal;
            fixture.site.lock().unwrap().forged_response = forged;
            let result = fixture.target().dispatch(permit).unwrap();
            if forged && role == "submission" {
                assert_eq!(result, Receipt::PossiblySent);
                assert!(fixture.observe().is_err());
                break;
            }
            assert_eq!(result, Receipt::Acknowledged);
            let after = fixture.observe().unwrap();
            if role == "draft" {
                assert!(fixture.site.lock().unwrap().submitted.is_none());
                assert!(
                    after
                        .controls
                        .iter()
                        .any(|c| c.role == "draft" && c.value == value)
                );
                assert!(
                    !after
                        .controls
                        .iter()
                        .any(|c| c.role == "field" && c.value == value)
                );
            } else {
                assert!(after.controls.iter().any(|c| c.role == "confirmation"
                    && c.parent == control.id
                    && c.destination == destination
                    && c.value == value));
                let mut duplicate = Permit::fixture(&after, edit, Some(control.clone()));
                duplicate.ordinal = ordinal + 1;
                assert!(fixture.target().dispatch(duplicate).is_err());
            }
        }
        assert_eq!(
            fixture.site.lock().unwrap().attempted,
            ["navigate", "draft", "submission"]
        );
    }
}

#[test]
fn a26_unreviewable_addresses_and_spoofed_controls_never_bind() {
    assert_eq!(post_url(DEST, POST), Some("https://example.org/save"));
    for bad in [
        "GET https://example.org/save · subject",
        "POST http://example.org/save · subject",
        "POST https://other.example.org/save · subject",
        "POST https://example.org:8443/save · subject",
        "POST https://user@example.org/save · subject",
        "POST https://example.org/save?invisible=yes · subject",
        "POST https://example.org/save#hidden · subject",
        "POST https://example.org/save · subject&extra",
        "POST https://example.org/save · password",
        "POST https://example.org/save · ",
    ] {
        assert!(post_url(DEST, bad).is_none());
    }
    let mut spoof = json!({"ref":"1","parent":"2","role":"submission","name":"Title",
        "destination":POST,"within":"Help","hit":true,"enabled":true});
    assert!(control(&spoof, DEST, true).is_err());
    spoof["ref"] = json!("submission:1");
    assert!(control(&spoof, DEST, false).is_err());
}

#[test]
fn a26_uncorrelated_transport_events_are_not_evidence() {
    for problem in [
        "missing",
        "unrelated",
        "duplicate",
        "status",
        "cache",
        "insecure",
        "redirect",
    ] {
        let mut fixture = Fixture::open();
        let page = fixture.navigate();
        let observer = fixture.target().browser.pipe.lifecycle.clone();
        let action = "https://example.org/save";
        observer.expect_post(page.generation, action).unwrap();
        let request = json!({"sessionId":"S","method":"Network.requestWillBeSent",
            "params":{"frameId":"F","requestId":"8","type":"Fetch",
                "request":{"method":"POST","url":action,"hasPostData":true}}});
        let mut response = json!({"sessionId":"S","method":"Network.responseReceived",
            "params":{"frameId":"F","requestId":"8","type":"Fetch",
                "response":{"status":201,"url":action,"securityState":"secure","mimeType":"application/json",
                    "fromServiceWorker":false,"fromDiskCache":false}}});
        observer.event(&request);
        match problem {
            "unrelated" => response["params"]["requestId"] = json!("9"),
            "duplicate" => observer.event(&request),
            "status" => response["params"]["response"]["status"] = json!(204),
            "cache" => response["params"]["response"]["fromDiskCache"] = json!(true),
            "insecure" => response["params"]["response"]["securityState"] = json!("insecure"),
            "redirect" => response["params"]["response"]["url"] = json!(DEST),
            _ => {}
        }
        if problem != "missing" {
            observer.event(&response);
        }
        assert!(!observer.post_verified(), "{problem}");
    }
}

fn document_response() -> Value {
    let pin = super::super::lifecycle::EDITOR_HASH;
    json!({"frameId":"F","type":"Document","loaderId":"1","response":{
        "url":DEST,"status":200,"mimeType":"text/html","fromServiceWorker":false,"fromDiskCache":false,
        "headers":{"content-security-policy":format!("default-src 'none'; script-src {pin}; style-src-attr 'unsafe-inline'; form-action 'none'")}
    }})
}

fn vector_fixture(params: Value) -> Fixture {
    let mut f = Fixture::open();
    f.site.lock().unwrap().document_response = Some(params);
    f.navigate();
    f.site.lock().unwrap().snapshot_overrides = json!({
        "outline":[{"ref":"9","parent":"8","role":"canvas","name":"Board","within":"Art",
            "enabled":true,"hit":true,"bounds":[13,21,150,180]}],
        "drawing":{"ref":"9","tool":"rectangle","bounds":[13,21,150,180],
            "transform":[13,21,150,180,0,0,800,600,2,"8","7","6"],"objects":[]}
    });
    f
}

fn square(frame: &Frame) -> Permit {
    let mut s = step("draw_rectangle", "canvas", "Board", "rectangle_at", None);
    s.rect = Some([48, 71, 80, 80]);
    let mut permit = Permit::fixture(frame, s, Some(frame.controls[0].clone()));
    permit.ordinal = 2;
    permit
}

#[test]
fn a07_a25_vector_edit_binds_exact_geometry_and_reads_complete_document() {
    let mut f = vector_fixture(document_response());
    let initial = f.observe().unwrap();
    assert!(initial.canvas.as_ref().unwrap().complete);
    assert_eq!(initial.controls[0].effect, Effect::Draw);
    let mut changed = square(&initial);
    changed.step.rect = Some([49, 71, 80, 80]);
    assert!(f.target().dispatch(changed).is_err());
    let current = f.observe().unwrap();
    assert_eq!(
        f.target().dispatch(square(&current)).unwrap(),
        Receipt::Acknowledged
    );
    let post = f.observe().unwrap();
    assert_eq!(post.canvas.as_ref().unwrap().objects, [[48, 71, 80, 80]]);
    assert!(f.target().dispatch(square(&post)).is_err());
    assert_eq!(
        f.site.lock().unwrap().attempted,
        ["navigate", "pointerdown", "pointermove", "pointerup"]
    );
}

#[test]
fn a10_a19_stop_between_drag_events_withholds_all_remaining_segments() {
    for phase in ["pointerdown", "pointermove"] {
        let mut f = vector_fixture(document_response());
        let frame = f.observe().unwrap();
        let permit = square(&frame);
        f.site.lock().unwrap().cancel_after = Some((phase, permit.interrupt.clone()));
        assert_eq!(f.target().dispatch(permit).unwrap(), Receipt::PossiblySent);
        let site = f.site.lock().unwrap();
        assert_eq!(site.attempted.last().unwrap(), phase);
        assert_eq!(site.snapshot_overrides["drawing"]["objects"], json!([]));
    }
}

#[test]
fn a24_dom_cannot_grant_vector_authority_without_a_matching_editor_response() {
    for case in 0..14 {
        let mut p = document_response();
        let r = &mut p["response"];
        match case {
            0 => r["headers"] = json!({}),
            1 => {
                r["headers"]["content-security-policy"] =
                    json!("default-src 'none'; script-src 'unsafe-inline'")
            }
            2 => {
                r["headers"]["content-security-policy"] =
                    json!("default-src 'none', script-src 'none'")
            }
            3 => r["headers"]["Content-Security-Policy"] = json!("default-src 'none'"),
            4 => r["fromServiceWorker"] = json!(true),
            5 => r["fromDiskCache"] = json!(true),
            6 => r["url"] = json!("https://example.org/other"),
            7 => r["mimeType"] = json!("image/svg+xml"),
            8 => p["loaderId"] = json!("old"),
            9 => p["frameId"] = json!("child"),
            10 => r["headers"]["content-security-policy"] = json!("default-src 'none'"),
            11 => {
                r["headers"]["content-security-policy"] =
                    json!("default-src 'none'; script-src 'sha256-AAAA'")
            }
            12 => {
                r["headers"]["content-security-policy"] = json!(format!(
                    "default-src 'none'; script-src {} 'unsafe-inline'",
                    super::super::lifecycle::EDITOR_HASH
                ))
            }
            _ => p["type"] = json!("Fetch"),
        }
        let mut f = vector_fixture(p);
        let frame = f.observe().unwrap();
        assert_eq!(frame.controls[0].effect, Effect::Read, "case {case}");
        assert!(!frame.canvas.as_ref().unwrap().complete);
        assert!(f.target().dispatch(square(&frame)).is_err());
        assert_eq!(f.site.lock().unwrap().attempted, ["navigate"]);
    }
}

// Synthetic 150x180 white PNGs. Only the second contains ink between
// (35,50) and (115,130). Exercise the real local decoder and orientation.
fn bitmap_png(painted: bool) -> &'static str {
    if painted {
        "iVBORw0KGgoAAAANSUhEUgAAAJYAAAC0CAAAAABTDooDAAAAlElEQVR42u3awQkAMAwDMe+/dDtBfqENQTeB8Ns5IwsWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhbWPla6a2K9nwILCwsLCwsLCwsLCwsLCwsLCwsLCwsLCwsLCwsLCwsLCwsLCwsLCwsLCwsLC2sVa+Zf/kNYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYVRdO6tXSfvyUtwAAAABJRU5ErkJggg=="
    } else {
        "iVBORw0KGgoAAAANSUhEUgAAAJYAAAC0CAAAAABTDooDAAAAhElEQVR42u3OAQ0AAAwCIPuX1hrfBwlIT4qWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaW1ofWAKyMFLDiwPc+AAAAAElFTkSuQmCC"
    }
}

fn bitmap_fixture() -> Fixture {
    let mut p = document_response();
    p["response"]["headers"]["content-security-policy"] = json!(format!(
        "default-src 'none'; script-src {}",
        super::super::lifecycle::RASTER_HASH
    ));
    let f = vector_fixture(p);
    f.site.lock().unwrap().snapshot_overrides["drawing"]["bitmap"] = json!(true);
    f
}

#[test]
fn a16_bitmap_needs_scoped_vision_and_matching_editor_kind() {
    let mut f = bitmap_fixture();
    let passive = f.observe().unwrap();
    let canvas = passive.canvas.as_ref().unwrap();
    assert!(canvas.bitmap && !canvas.complete && canvas.pixels.is_none());
    let s = square(&passive).step;
    assert!(f.target().observe(Some(&s), false, deadline()).is_err());
    assert!(f.target().dispatch(square(&passive)).is_err());
    assert_eq!(f.site.lock().unwrap().captures, 0);
    let mut other = vector_fixture(document_response());
    other.site.lock().unwrap().snapshot_overrides["drawing"]["bitmap"] = json!(true);
    assert!(other.target().observe(Some(&s), true, deadline()).is_err());
    assert_eq!(other.site.lock().unwrap().captures, 0);
}

#[cfg(target_os = "macos")]
#[test]
fn a07_a20_a25_bitmap_sources_must_agree_on_the_entire_surface_before_and_after() {
    let mut f = bitmap_fixture();
    let s = square(&f.observe().unwrap()).step;
    f.site.lock().unwrap().capture_allowed = true;
    let first = f.target().observe(Some(&s), true, deadline()).unwrap();
    assert!(first.controls[0].visual);
    assert_eq!(
        first.canvas.as_ref().unwrap().pixels,
        Some(vec![255; 150 * 180])
    );
    let current = f.target().observe(Some(&s), true, deadline()).unwrap();
    assert_eq!(
        f.target().dispatch(square(&current)).unwrap(),
        Receipt::Acknowledged
    );
    let verified = f.target().observe(Some(&s), true, deadline()).unwrap();
    let data = verified.canvas.as_ref().unwrap().pixels.as_ref().unwrap();
    assert_eq!(data.iter().filter(|v| **v == 0).count(), 320);
    assert_eq!(data[50 * 150 + 35], 0);
    assert_eq!(data[130 * 150 + 115], 0);
    f.site.lock().unwrap().stray_pixel = true;
    assert!(f.target().observe(Some(&s), true, deadline()).is_err());
    let site = f.site.lock().unwrap();
    assert_eq!(site.captures, 4);
    assert_eq!(
        site.attempted,
        ["navigate", "pointerdown", "pointermove", "pointerup"]
    );
}

#[cfg(target_os = "macos")]
#[test]
fn a19_a25_bitmap_mismatch_or_expired_frame_never_starts_a_drag() {
    for mismatch in [true, false] {
        let mut f = bitmap_fixture();
        let s = square(&f.observe().unwrap()).step;
        f.site.lock().unwrap().capture_allowed = true;
        f.site.lock().unwrap().stray_pixel = mismatch;
        let frame = f.target().observe(Some(&s), true, deadline());
        if mismatch {
            assert!(frame.is_err());
        } else {
            f.target().vision_time = Some(Instant::now() - Duration::from_millis(101));
            assert!(f.target().dispatch(square(&frame.unwrap())).is_err());
        }
        assert_eq!(f.site.lock().unwrap().attempted, ["navigate"]);
    }
}
