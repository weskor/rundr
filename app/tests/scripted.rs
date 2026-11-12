//! Scripted input on a scene: the real binary, headless, driven by a `--script` and read back
//! from the `--tree` dump.

use serde_json::Value;

mod common;

/// The elements of a tree dump.
fn elements(tree: &Value) -> &Vec<Value> {
    tree["elements"].as_array().expect("the dump lists its elements")
}

/// The pane whose terminal has the keyboard, if any (a scene starts with none: the keyboard
/// moves only when something is focused).
fn focused_pane(tree: &Value) -> Option<String> {
    let focused: Vec<&str> = elements(tree).iter().filter(|e| e["focused"] == true).filter_map(|e| e["path"].as_str()).filter(|p| p.contains("/pane-")).collect();
    assert!(focused.len() <= 1, "at most one terminal has the keyboard: {focused:?}");
    focused.first().and_then(|path| path.split('/').find(|part| part.starts_with("pane-"))).map(str::to_owned)
}

fn has(tree: &Value, key: &str) -> bool {
    elements(tree).iter().any(|e| e["key"] == key)
}

fn dump(scene: &str, script: Option<&str>) -> Value {
    static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("rundr-scripted-{}-{}", std::process::id(), RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let tree = dir.join("tree.json");
    let mut args: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--tree", &tree];
    let events = dir.join("events.json");
    if let Some(script) = script {
        std::fs::write(&events, script).unwrap();
        args.extend([&"--script" as &dyn AsRef<std::ffi::OsStr>, &events]);
    }
    common::run(scene, "dark", &args);
    let tree = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    tree
}

/// Pressing a toast dismisses it and shows the agent it names (`agent.focus`).
#[test]
fn pressing_a_toast_dismisses_it_and_focuses_its_agent() {
    let before = dump("toast", None);
    assert!(has(&before, "toast-1"), "the scene shows its toast");
    assert_ne!(focused_pane(&before).as_deref(), Some("pane-p2"));

    let after = dump("toast", Some(r#"[{"t": 0.5, "type": "tap", "key": "toast-1"}]"#));
    assert!(!has(&after, "toast-1"), "the pressed toast is gone");
    assert_eq!(focused_pane(&after).as_deref(), Some("pane-p2"), "the toast named the agent in the second pane");
}

/// The rect `[x, y, w, h]` of the element with `key`.
fn rect(tree: &Value, key: &str) -> [f64; 4] {
    let e = elements(tree).iter().find(|e| e["key"] == key).unwrap_or_else(|| panic!("no element {key:?}"));
    let r: Vec<f64> = e["rect"].as_array().unwrap().iter().filter_map(Value::as_f64).collect();
    r.try_into().unwrap()
}

/// The text of the element with `key`.
fn words(tree: &Value, key: &str) -> String {
    let e = elements(tree).iter().find(|e| e["key"] == key).unwrap_or_else(|| panic!("no element {key:?}"));
    e["text"].as_str().unwrap_or_default().to_owned()
}

/// The left edge of the words of a sidebar row (its title; for a project header, its name): where the row's
/// indentation shows, since every row box spans the sidebar.
fn title_x(tree: &Value, key: &str) -> f64 {
    let ends = [format!("/{key}/label"), format!("/{key}/lines/line1/label"), format!("/{key}/#1")];
    let e = elements(tree).iter().find(|e| e["path"].as_str().is_some_and(|p| ends.iter().any(|end| p.ends_with(end.as_str())))).unwrap_or_else(|| panic!("no title for {key:?}"));
    e["rect"][0].as_f64().unwrap()
}

/// Every element whose text or label says `what`.
fn says(tree: &Value, what: &str) -> bool {
    elements(tree).iter().any(|e| ["text", "label"].iter().any(|k| e[k].as_str().is_some_and(|t| t.contains(what))))
}

/// One project with nothing but spaces is as plain as the Spaces list was: no project header, no sort or review tools.
#[test]
fn with_no_work_the_sidebar_is_as_plain_as_the_spaces_list() {
    for scene in ["pane", "split"] {
        let tree = dump(scene, None);
        assert!(has(&tree, "space-sp1") || has(&tree, "space-sp2"), "{scene}: the space is a row");
        // With no header above it the row says what it is: the space's name (the repository's) and the branch.
        assert!(says(&tree, "rundr") && says(&tree, "design-system-kit"), "{scene}: the row names its space and its branch");
        assert!(!elements(&tree).iter().any(|e| e["key"].as_str().is_some_and(|k| k.starts_with("project-"))), "{scene}: no header");
        assert!(!has(&tree, "agents-sort") && !has(&tree, "review-board"), "{scene}: no tools for what is not there");
    }
}

/// Every space lands at the level of its place: a project header (with its lead), then its main checkout, its work
/// items' worktrees (the worker's sub-agent under its row) and a worktree opened by hand, each deeper than the
/// header; a space outside any repository is an entry of its own, level with the headers; a lead's own space is not a row.
#[test]
fn each_space_lands_at_the_level_of_its_place() {
    let tree = dump("review", None);
    let order = [
        "project-rundr", "space-sp1", "review-w1", "sub-t14", "review-w3", "review-w4", "review-w5", "review-w6", "review-w8", "space-spt30",
        "project-herdr-core", "space-sp2", "review-w2", "review-w7", "review-w9", "review-w10", "space-spt31",
    ];
    let tops: Vec<f64> = order.iter().map(|key| rect(&tree, key)[1]).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "rows should run {order:?} from the top: {tops:?}");
    let x = |key: &str| title_x(&tree, key);
    // Three levels: the header, its rows, the worker's sub-agent; and the rows of a project all start at one depth.
    assert!(x("project-rundr") < x("space-sp1") && x("space-sp1") < x("sub-t14"), "header < row < sub-agent");
    for row in ["review-w1", "review-w3", "space-spt30", "space-sp1"] {
        assert_eq!(x(row), x("review-w1"), "{row} is a row of its project");
    }
    assert!(!has(&tree, "group-other"), "no Other header: its spaces are entries of their own");
    assert_eq!(x("space-spt31"), x("project-rundr"), "an outside space's name is level with a project's");
    assert_eq!(rect(&tree, "avatar-spt31")[0], rect(&tree, "project-avatar-rundr")[0], "and its avatar is in the headers' column");
    for lead_space in ["space-sp10", "space-sp20"] {
        assert!(!has(&tree, lead_space), "{lead_space}: the lead is the header, not a row");
    }
    assert_eq!(words(&tree, "project-status-rundr"), "lead working");
    assert!(!has(&tree, "project-status-herdr-core"), "no lead: no status word, the Start control says it");
    assert!(has(&tree, "project-start-herdr-core") && !has(&tree, "project-start-rundr"));
}

/// Pressing a project's header opens that project's lead (a running one is shown; one whose agent ended starts again
/// in its terminal). The header has no fold control and its rows are always there.
#[test]
fn a_header_opens_its_projects_lead_and_nothing_folds() {
    let rundr = dump("review", Some(r#"[{"t": 0.4, "type": "tap", "key": "project-rundr"}]"#));
    assert_eq!(focused_pane(&rundr).as_deref(), Some("pane-p10"), "rundr's lead");
    let core = dump("review", Some(r#"[{"t": 0.4, "type": "tap", "key": "project-start-herdr-core"}]"#));
    assert_eq!(focused_pane(&core).as_deref(), Some("pane-p20"), "herdr-core's, not rundr's");
    let core = dump("review", Some(r#"[{"t": 0.4, "type": "tap", "key": "project-herdr-core"}]"#));
    assert_eq!(focused_pane(&core).as_deref(), Some("pane-p20"));
    // Where the chevron was is the project's avatar: pressing it is pressing the header (the lead opens), and nothing hides.
    let (x, y) = centre_of_key(&rundr, "project-avatar-rundr");
    let on_avatar = dump("review", Some(&format!(r#"[{{"t": 0.4, "type": "tap", "x": {x}, "y": {y}}}]"#)));
    assert_eq!(focused_pane(&on_avatar).as_deref(), Some("pane-p10"), "the avatar is part of the header's press target");
    for tree in [&rundr, &on_avatar] {
        assert!(has(tree, "review-w1") && has(tree, "space-sp1") && has(tree, "review-w2"), "every project's rows are shown");
        assert!(!elements(tree).iter().any(|e| e["key"].as_str().is_some_and(|k| k.contains("fold")) || e["label"].as_str().is_some_and(|l| l.starts_with("Fold ") || l.starts_with("Unfold "))), "nothing to fold");
    }
}

/// By urgency every project's rows are in one list, needs you first, then comments and failing checks, ready,
/// working, idle; each row says which project it is of.
#[test]
fn the_urgency_view_lists_all_projects_most_urgent_first() {
    let tree = dump("review", Some(r#"[{"t": 0.4, "type": "tap", "key": "agents-sort"}]"#));
    assert!(!elements(&tree).iter().any(|e| e["key"].as_str().is_some_and(|k| k.starts_with("project-start-") || k.starts_with("project-status-"))), "flat: no project headers (a running lead is an entry of its own)");
    let order = ["review-w2", "review-w1", "review-w3", "review-w4", "review-w5", "review-w10", "space-spt31"];
    let tops: Vec<f64> = order.iter().map(|key| rect(&tree, key)[1]).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{order:?} from the top: {tops:?}");
    assert!(says(&tree, "herdr-core") && says(&tree, "rundr"), "a row names its project (after its branch), the request's facts are in its tooltip");
    assert!(has(&tree, "project-rundr"), "a running lead is an entry of its own");
}

/// Pressing a work item's row shows its worker, and the lead's key shows the lead that already runs.
#[test]
fn a_review_row_goes_to_its_worker_and_the_lead_key_goes_to_the_lead() {
    let before = dump("review", None);
    assert_ne!(focused_pane(&before).as_deref(), Some("pane-p13"));
    let to_worker = dump("review", Some(r#"[{"t": 0.5, "type": "tap", "key": "review-w3"}]"#));
    assert_eq!(focused_pane(&to_worker).as_deref(), Some("pane-p13"), "w3's worker is the terminal in its space");
    // The lead is the live terminal labelled rundr.role=lead: its key focuses it rather than starting another.
    let to_lead = dump("review", Some(r#"[{"t": 0.5, "type": "key", "name": "a", "ctrl": true, "shift": true}]"#));
    assert_eq!(focused_pane(&to_lead).as_deref(), Some("pane-p10"), "the shown space is in the rundr project: its lead");
    assert_eq!(headers(&to_lead).len(), 2, "no new project, no new lead");
}

/// `lead.open` chooses the lead by the shown space: from a space of the herdr-core project it is herdr-core's
/// lead (not rundr's); from a space that is in no repository it says so and starts nothing.
#[test]
fn the_lead_key_opens_the_lead_of_the_project_of_the_shown_space() {
    let from_core = dump("review", Some(r#"[{"t": 0.4, "type": "tap", "key": "space-sp2"}, {"t": 0.9, "type": "key", "name": "a", "ctrl": true, "shift": true}]"#));
    assert_eq!(focused_pane(&from_core).as_deref(), Some("pane-p20"), "herdr-core's lead, not rundr's");
    // spt31 is open in /tmp/scratch, no repository: the key says so and starts nothing.
    let outside = dump("review", Some(r#"[{"t": 0.5, "type": "tap", "key": "space-spt31"}, {"t": 0.8, "type": "key", "name": "a", "ctrl": true, "shift": true}]"#));
    assert!(says(&outside, "lead.open failed") && says(&outside, "git repository"), "it says why");
    assert_eq!(headers(&outside).len(), 2, "and starts no lead");
}

/// The element with `key` that sits under an element keyed `under` (a token's own parts).
fn part(tree: &Value, under: &str, key: &str) -> bool {
    elements(tree).iter().any(|e| e["key"] == key && e["path"].as_str().is_some_and(|p| p.contains(&format!("/{under}/"))))
}

/// The board draws a lane per project, the same stations at the same places in every lane, each item as a token at
/// the station of its request, the lead where its lane starts, and counts at the stations.
#[test]
fn the_board_is_a_flow_diagram_with_a_lane_per_project() {
    let tree = dump("board", None);
    assert!(has(&tree, "lane-rundr") && has(&tree, "lane-herdr-core"), "one lane per project");
    assert!(rect(&tree, "lane-rundr")[1] < rect(&tree, "lane-herdr-core")[1], "in the order of the sidebar");
    // Left to right: drafting, in review, ready, merged, closed; "needs fixing" under "in review".
    let x = |lane: &str, station: &str| rect(&tree, &format!("node-{lane}-{station}"));
    let line = ["drafting", "in-review", "ready", "merged", "closed"];
    for lane in ["rundr", "herdr-core"] {
        let xs: Vec<f64> = line.iter().map(|st| x(lane, st)[0]).collect();
        assert!(xs.windows(2).all(|w| w[0] < w[1]), "{lane}: {xs:?}");
        assert_eq!(x(lane, "fixing")[0], x(lane, "in-review")[0], "{lane}: the fix label is under in review");
        assert!(x(lane, "fixing")[1] > x(lane, "in-review")[1] + 20.0);
        assert!(rect(&tree, &format!("lead-{lane}"))[0] < xs[0], "{lane}: the lead is where the lane starts");
    }
    for st in line.iter().chain(&["fixing"]) {
        assert_eq!(x("rundr", st)[0], x("herdr-core", st)[0], "{st}: states align across projects");
    }
    // Each token stands under its station's label, in its column.
    let stands = [("w1", "fixing"), ("w2", "fixing"), ("w3", "ready"), ("w4", "ready"), ("w5", "in-review"), ("w6", "drafting"), ("w7", "drafting"), ("w8", "merged"), ("w9", "closed"), ("w10", "in-review")];
    for (id, station) in stands {
        let lane = if ["w2", "w7", "w9", "w10"].contains(&id) { "herdr-core" } else { "rundr" };
        let token = rect(&tree, &format!("token-{id}@{station}"));
        let node = x(lane, station);
        assert!(token[1] > node[1] + node[3], "{id} is under its station");
        assert!(token[0] < node[0] + node[2] && token[0] + token[2] > node[0], "{id} is in its station's column");
    }
    assert_eq!((words(&tree, "count-rundr-ready").as_str(), words(&tree, "count-rundr-fixing").as_str(), words(&tree, "count-herdr-core-closed").as_str()), ("2", "1", "1"));
    assert_eq!(words(&tree, "lead-status-rundr"), "lead working", "each lane starts at its lead, with its status");
    assert_eq!(words(&tree, "lead-status-herdr-core"), "lead not running", "herdr-core's agent has ended");
    // A failed fetch is marked on the token itself.
    assert!(part(&tree, "token-w10@in-review", "fetch-error") && !part(&tree, "token-w5@in-review", "fetch-error"));
    // The columns of the old board are gone.
    assert!(!elements(&tree).iter().any(|e| e["key"].as_str().is_some_and(|k| k.starts_with("card-") || k.starts_with("board-col-") || k.starts_with("board-head-"))));
}

/// Pressing a token shows its detail (and pressing it again hides it): the request, its checks and threads, a
/// failed fetch in full, and what the cards offered, merge only when ready.
#[test]
fn pressing_a_token_shows_its_detail_with_the_actions_the_cards_had() {
    let none = dump("board", None);
    assert!(!has(&none, "board-detail") && !elements(&none).iter().any(|e| e["key"].as_str().is_some_and(|k| k.starts_with("board-merge-"))), "nothing is merged from the diagram itself");
    let ready = dump("board", Some(r#"[{"t": 0.5, "type": "tap", "key": "token-w3@ready"}]"#));
    assert!(has(&ready, "board-detail") && says(&ready, "#31 Fix palette scoring") && says(&ready, "6/6 passed"));
    assert!(has(&ready, "board-go-w3") && has(&ready, "board-open-w3") && has(&ready, "board-merge-w3"), "go to the worker, open the request, merge");
    let review = dump("board", Some(r#"[{"t": 0.5, "type": "tap", "key": "token-w5@in-review"}]"#));
    assert!(has(&review, "board-go-w5") && has(&review, "board-open-w5") && !has(&review, "board-merge-w5"), "merge only when ready");
    let comments = dump("board", Some(r#"[{"t": 0.5, "type": "tap", "key": "token-w1@fixing"}]"#));
    assert!(says(&comments, "3 unresolved") && says(&comments, "13/13 passed"));
    let failing = dump("board", Some(r#"[{"t": 0.5, "type": "tap", "key": "token-w2@fixing"}]"#));
    assert!(says(&failing, "3 failed"));
    let error = dump("board", Some(r#"[{"t": 0.5, "type": "tap", "key": "token-w10@in-review"}]"#));
    assert!(says(&error, "`gh` is not logged in to github.com"), "the fetch error, in full, in the detail");
    assert!(has(&error, "detail-error"));
    let closed = dump("board", Some(r#"[{"t": 0.5, "type": "tap", "key": "token-w3@ready"}, {"t": 0.9, "type": "tap", "key": "token-w3@ready"}]"#));
    assert!(!has(&closed, "board-detail"), "pressed again: hidden");
    let by_button = dump("board", Some(r#"[{"t": 0.5, "type": "tap", "key": "token-w3@ready"}, {"t": 0.9, "type": "tap", "key": "detail-close"}]"#));
    assert!(!has(&by_button, "board-detail"));
}

/// Merge is offered for a ready item only; it asks, naming the request, its title and where it goes; cancelling
/// changes nothing; confirming moves the token to merged and the counts follow.
#[test]
fn merging_is_offered_when_ready_asks_first_and_moves_the_token_when_confirmed() {
    let open = r#"{"t": 0.5, "type": "tap", "key": "token-w3@ready"}"#;
    let asked = dump("board", Some(&format!(r#"[{open}, {{"t": 0.9, "type": "tap", "key": "board-merge-w3"}}]"#)));
    assert!(has(&asked, "confirm-ok"), "it asks first");
    assert!(says(&asked, "#31") && says(&asked, "Fix palette scoring") && says(&asked, "`main`"), "naming the request, its title and the target");
    assert!(has(&asked, "token-w3@ready"), "nothing moved yet");
    let cancelled = dump("board", Some(&format!(r#"[{open}, {{"t": 0.9, "type": "tap", "key": "board-merge-w3"}}, {{"t": 1.5, "type": "tap", "key": "confirm-cancel"}}]"#)));
    assert!(!has(&cancelled, "confirm-ok") && has(&cancelled, "board-merge-w3") && has(&cancelled, "token-w3@ready"), "cancelled: still ready, still offered");
    let merged = dump("board", Some(&format!(r#"[{open}, {{"t": 0.9, "type": "tap", "key": "board-merge-w3"}}, {{"t": 1.5, "type": "tap", "key": "confirm-ok"}}]"#)));
    assert!(has(&merged, "token-w3@merged") && !has(&merged, "token-w3@ready"), "w3 stands at merged");
    assert!(rect(&merged, "token-w3@merged")[0] > rect(&merged, "node-rundr-ready")[0] + 100.0);
    assert!(!has(&merged, "board-merge-w3"), "a merged item offers no merge");
    assert_eq!((words(&merged, "count-rundr-ready").as_str(), words(&merged, "count-rundr-merged").as_str()), ("1", "2"));
}

/// Going to a worker from the detail leaves the board and shows the worker.
#[test]
fn the_detail_goes_to_the_worker_and_closes_the_board() {
    let tree = dump("board", Some(r#"[{"t": 0.5, "type": "tap", "key": "token-w3@ready"}, {"t": 0.9, "type": "tap", "key": "board-go-w3"}]"#));
    assert!(!has(&tree, "board"), "the board is gone");
    assert_eq!(focused_pane(&tree).as_deref(), Some("pane-p13"));
}

/// A project's lead is where its lane starts: pressing it opens the lead (or starts it) and leaves the board.
#[test]
fn a_lanes_lead_opens_the_lead_and_closes_the_board() {
    let running = dump("board", Some(r#"[{"t": 0.5, "type": "tap", "key": "lead-rundr"}]"#));
    assert!(!has(&running, "board"));
    assert_eq!(focused_pane(&running).as_deref(), Some("pane-p10"), "rundr's lead");
    let ended = dump("board", Some(r#"[{"t": 0.5, "type": "tap", "key": "lead-herdr-core"}]"#));
    assert_eq!(focused_pane(&ended).as_deref(), Some("pane-p20"), "herdr-core's lead terminal (its agent starts again there)");
}

/// One project is one lane; four projects with thirty items are four lanes that stack tall and scroll, with
/// nothing overlapping inside a lane.
#[test]
fn one_project_is_one_lane_and_many_projects_with_many_items_scroll_without_overlap() {
    let one = dump("board-one", None);
    assert_eq!(elements(&one).iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("lane-"))).count(), 1);
    let many = dump("board-many", None);
    let lanes: Vec<String> = elements(&many).iter().filter_map(|e| e["key"].as_str()).filter(|k| k.starts_with("lane-")).map(str::to_owned).collect();
    assert_eq!(lanes.len(), 4, "{lanes:?}");
    assert_eq!(elements(&many).iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("token-"))).count(), 30, "every item is a token");
    // Inside the first lane no two tokens overlap.
    let tokens: Vec<[f64; 4]> = elements(&many)
        .iter()
        .filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("token-")) && e["path"].as_str().is_some_and(|p| p.contains(&format!("/{}/", lanes[0]))))
        .filter_map(|e| Some([e["rect"][0].as_f64()?, e["rect"][1].as_f64()?, e["rect"][2].as_f64()?, e["rect"][3].as_f64()?]))
        .collect();
    assert!(tokens.len() >= 8);
    for (i, a) in tokens.iter().enumerate() {
        for b in &tokens[i + 1..] {
            let apart = a[0] + a[2] <= b[0] + 0.5 || b[0] + b[2] <= a[0] + 0.5 || a[1] + a[3] <= b[1] + 0.5 || b[1] + b[3] <= a[1] + 0.5;
            assert!(apart, "tokens overlap: {a:?} {b:?}");
        }
    }
    // The lanes stack taller than the window: the surface scrolls.
    let last = rect(&many, lanes.last().unwrap());
    assert!(last[1] + last[3] > 640.0, "the last lane reaches past the window: {last:?}");
}

/// A scene touches no files, no core and no processes, whatever a script reaches in it: starting the lead
/// (which writes the lead's instructions in a real run) wrote `lead/AGENTS.md` into the home once.
#[test]
fn a_scene_never_writes_the_lead_files_or_anything_else_in_the_home() {
    let home = std::env::temp_dir().join(format!("rundr-scene-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let dir = std::env::temp_dir().join(format!("rundr-scene-script-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (events, tree) = (dir.join("events.json"), dir.join("tree.json"));
    // `split` is in no repository the work items know: the key says so. (It also starts nothing and writes nothing.)
    std::fs::write(&events, r#"[{"t": 0.5, "type": "key", "name": "a", "ctrl": true, "shift": true}, {"t": 1.0, "type": "key", "name": "r", "ctrl": true, "shift": true}]"#).unwrap();
    common::run_with("split", "dark", &[&"--script", &events, &"--tree", &tree], &[("RUNDR_HOME", home.to_str().unwrap())]);
    // herdr-core's lead shows a shell: its Start button restarts the agent there (no file, no core in a scene).
    std::fs::write(&events, r#"[{"t": 0.8, "type": "tap", "key": "lead-herdr-core"}, {"t": 1.4, "type": "tap", "key": "project-herdr-core"}, {"t": 1.8, "type": "key", "name": "r", "ctrl": true, "shift": true}]"#).unwrap();
    common::run_with("board", "dark", &[&"--script", &events, &"--tree", &tree], &[("RUNDR_HOME", home.to_str().unwrap())]);
    let tree: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    assert!(has(&tree, "board"), "the scene ran");
    let left: Vec<String> = std::fs::read_dir(&home).unwrap().filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().into_owned())).collect();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&home);
    assert!(left.is_empty(), "a scene wrote into the home: {left:?}");
}

/// The keys of the project headers of a `trees` dump, top to bottom (not their avatar, status, start or may-merge parts).
fn headers(tree: &Value) -> Vec<String> {
    let mut keys: Vec<(f64, String)> = elements(tree)
        .iter()
        .filter_map(|e| e["key"].as_str().filter(|k| k.starts_with("project-") && !["project-avatar-", "project-status-", "project-start-", "project-maymerge-", "project-suffix-"].iter().any(|p| k.starts_with(p))).map(|k| (e["rect"][1].as_f64().unwrap(), k.to_owned())))
        .collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    keys.dedup_by(|a, b| a.1 == b.1);
    keys.into_iter().map(|(_, k)| k).collect()
}

/// Two repositories called `api` are two projects: two headers that say apart which is which, each with its own rows
/// and lead.
#[test]
fn two_repositories_with_one_folder_name_are_two_projects_in_the_sidebar() {
    let tree = dump("trees", None);
    let heads = headers(&tree);
    assert_eq!(heads.len(), 2, "{heads:?}");
    assert!(heads.iter().all(|k| k.starts_with("project-api-")) && heads[0] != heads[1]);
    assert!(says(&tree, "api (a)") && says(&tree, "api (b)"), "each says where it is");
    assert_eq!(words(&tree, &heads[0].replace("project-", "project-status-")), "lead needs you");
    assert!(!has(&tree, &heads[1].replace("project-", "project-status-")) && has(&tree, &heads[1].replace("project-", "project-start-")), "no lead: Start alone");
    // Each has its rows, always shown.
    assert!(has(&tree, "space-sp2") && has(&tree, "space-sp1") && has(&tree, "space-sp3"));
    // Starting the lead of the second is that repository's, not the first's (the first's lead is running).
    let start = heads[1].replace("project-", "project-start-");
    let started = dump("trees", Some(&format!(r#"[{{"t": 0.4, "type": "tap", "key": "{start}"}}]"#)));
    assert_ne!(focused_pane(&started).as_deref(), Some("pane-p10"), "not the other api's lead");
}

/// A space stays where it lives when its tab or pane is switched: it never moves to another project.
#[test]
fn switching_a_tab_does_not_move_a_space_between_projects() {
    let before = dump("trees", None);
    let after = dump("trees", Some(r#"[{"t": 0.4, "type": "key", "name": "2", "ctrl": true}]"#));
    assert_eq!(focused_pane(&after).as_deref(), Some("pane-p5"), "the review tab is shown");
    // Each space stays between the same headers (a row may change height: its agent's age shows or not).
    let place = |tree: &Value| {
        let mut all: Vec<(f64, String)> = headers(tree).into_iter().chain(["space-sp1", "space-sp3", "space-sp2", "space-sp4"].map(str::to_owned)).map(|k| (rect(tree, &k)[1], k)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|(_, k)| k).collect::<Vec<_>>()
    };
    assert_eq!(place(&before), place(&after), "no space moved to another project");
    assert_eq!(headers(&before), headers(&after));
}

/// A space with three agents (two in a tab, one in another tab that needs you): each has a row, pressing one goes to
/// its own pane, and agent.next walks them in the order shown.
#[test]
fn every_agent_of_a_space_has_a_row_and_agent_next_reaches_it() {
    let tree = dump("trees", None);
    assert!(has(&tree, "ag-t1") && has(&tree, "ag-t6") && !has(&tree, "ag-t5"), "the most urgent is the space's own row; the other two are rows under it");
    assert!(says(&tree, "Refactor the router") && says(&tree, "Write the changelog"));
    let to_second = dump("trees", Some(r#"[{"t": 0.4, "type": "tap", "key": "ag-t6"}]"#));
    assert_eq!(focused_pane(&to_second).as_deref(), Some("pane-p6"));
    // The row whose agent needs you goes to that agent's pane, in the other tab.
    let to_blocked = dump("trees", Some(r#"[{"t": 0.4, "type": "tap", "key": "space-sp1"}]"#));
    assert_eq!(focused_pane(&to_blocked).as_deref(), Some("pane-p5"));
    // From the first agent (t1): the next shown is t6, then the worktree's.
    let next = dump("trees", Some(r#"[{"t": 0.4, "type": "key", "name": "Down", "alt": true}]"#));
    assert_eq!(focused_pane(&next).as_deref(), Some("pane-p6"));
    let twice = dump("trees", Some(r#"[{"t": 0.4, "type": "key", "name": "Down", "alt": true}, {"t": 0.7, "type": "key", "name": "Down", "alt": true}]"#));
    assert_eq!(focused_pane(&twice).as_deref(), Some("pane-p3"));
}

/// The numbers and the keys follow the screen: the lead's space is where its header is, and alt+N, space.next and the
/// rail's numbers agree.
#[test]
fn keyboard_order_matches_the_screen_in_the_list_and_the_rail() {
    let tree = dump("trees", None);
    let heads = headers(&tree);
    // Top to bottom: lead (header a), a's rows, header b, its row, Other's.
    let order = [heads[0].as_str(), "space-sp1", "space-sp3", heads[1].as_str(), "space-sp2", "space-sp4"];
    let tops: Vec<f64> = order.iter().map(|k| rect(&tree, k)[1]).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    // The lead's space is the first, then a's rows: alt+1 is the lead, alt+3 the worktree, alt+4 the second api.
    for (n, pane) in [(1, "pane-p10"), (3, "pane-p3"), (4, "pane-p2"), (5, "pane-p4")] {
        let went = dump("trees", Some(&format!(r#"[{{"t": 0.4, "type": "key", "name": "{n}", "alt": true}}]"#)));
        assert_eq!(focused_pane(&went).as_deref(), Some(pane), "alt+{n}");
    }
    let next = dump("trees", Some(r#"[{"t": 0.4, "type": "key", "name": "PageDown", "ctrl": true, "shift": true}]"#));
    assert_eq!(focused_pane(&next).as_deref(), Some("pane-p3"), "space.next from sp1 is the next row on screen (the worktree)");
    let prev = dump("trees", Some(r#"[{"t": 0.4, "type": "key", "name": "PageUp", "ctrl": true, "shift": true}]"#));
    assert_eq!(focused_pane(&prev).as_deref(), Some("pane-p10"), "space.prev from sp1 is the lead above it");
    // The rail: the same order, numbered, the lead in it with its mark.
    let rail = dump("trees", Some(r#"[{"t": 0.4, "type": "key", "name": "b", "ctrl": true, "shift": true}]"#));
    let rows = [heads[0].as_str(), "space-sp1", "space-sp3", "space-sp2", "space-sp4"];
    let tops: Vec<f64> = rows.iter().map(|k| rect(&rail, k)[1]).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "rail: {tops:?}");
    assert!(says(&rail, "lead blocked"), "a blocked lead is visible in the rail");
}

/// A blocked agent is never invisible: with nothing folding, its row shows its mark whatever the header says.
#[test]
fn a_blocked_agent_shows_on_its_row_whatever_the_header_says() {
    let tree = dump("needs-you", None);
    assert!(has(&tree, "space-sp2") && has(&tree, "project-herdr-core"));
    let mark = |row: &str| elements(&tree).iter().any(|e| e["text"] == "!" && e["path"].as_str().is_some_and(|p| p.contains(&format!("/{row}/"))));
    assert!(mark("space-sp2"), "the row of the agent that needs you says so");
    assert!(!mark("space-sp1"), "the one that only works does not");
}

/// What the tooltip of the element with `key` says.
fn help_of(tree: &Value, key: &str) -> String {
    elements(tree).iter().find(|e| e["key"] == key).and_then(|e| e["help"].as_str()).unwrap_or_default().to_owned()
}

/// The sidebar is one line per row: a worktree row is the branch, the review word and the agent's mark at a kit row's
/// height; the request's facts moved to its tooltip, and a failed fetch is still a state of the row itself.
#[test]
fn every_sidebar_row_is_one_kit_row_high_and_the_second_line_is_in_the_tooltip() {
    for scene in ["review", "projects"] {
        let tree = dump(scene, None);
        let rows: Vec<&Value> = elements(&tree).iter().filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("review-w") || k.starts_with("space-sp"))).collect();
        assert!(rows.len() >= 8, "{scene}: {}", rows.len());
        for row in rows {
            assert_eq!(row["rect"][3].as_f64(), Some(28.0), "{scene}: {} is one kit row high", row["key"]);
        }
    }
    let tree = dump("review", None);
    assert!(help_of(&tree, "review-w1").contains("#214") && help_of(&tree, "review-w1").contains("3 unresolved") && help_of(&tree, "review-w1").contains("13/13 passed"));
    assert!(!says(&tree, "3 unresolved") && !says(&tree, "13/13 passed"), "not on the row");
    // The fetch error: a danger word on the row, the whole message and the last review in the tooltip.
    assert!(part(&tree, "review-w10", "fetch-error") && !part(&tree, "review-w5", "fetch-error"));
    assert!(help_of(&tree, "review-w10").contains("Could not read the request") && help_of(&tree, "review-w10").contains("gh auth login") && help_of(&tree, "review-w10").contains("#22"));
}

/// [`dump`] with environment variables set for the run.
fn dump_env(scene: &str, script: Option<&str>, env: &[(&str, &str)]) -> Value {
    let dir = std::env::temp_dir().join(format!("rundr-scripted-env-{}-{scene}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (tree, events) = (dir.join("tree.json"), dir.join("events.json"));
    let mut args: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--tree", &tree];
    if let Some(script) = script {
        std::fs::write(&events, script).unwrap();
        args.extend([&"--script" as &dyn AsRef<std::ffi::OsStr>, &events]);
    }
    common::run_with(scene, "dark", &args, env);
    let tree = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    tree
}

/// The centre of the element with `key` whose path runs through `under`.
fn centre_of(tree: &Value, under: &str, key: &str) -> (f64, f64) {
    let e = elements(tree).iter().find(|e| e["key"] == key && e["path"].as_str().is_some_and(|p| p.contains(&format!("/{under}/")))).unwrap_or_else(|| panic!("no {key:?} under {under:?}"));
    let r: Vec<f64> = e["rect"].as_array().unwrap().iter().filter_map(Value::as_f64).collect();
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

/// The centre of the element with `key`.
fn centre_of_key(tree: &Value, key: &str) -> (f64, f64) {
    let r = rect(tree, key);
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

/// The review surface shows the request, what is compared with what, and the changed files with their marks: counts,
/// added, deleted and renamed, and a mark on the files that carry unresolved threads.
#[test]
fn the_review_surface_shows_the_request_what_it_compares_and_the_changed_files_with_their_marks() {
    let tree = dump("review-item", None);
    assert_eq!(words(&tree, "item-request"), "#214 Fix the login redirect");
    assert!(says(&tree, "comments") && says(&tree, "into main") && says(&tree, "changes requested"));
    assert!(says(&tree, "against its merge base 41d07e5 with origin/main (the request's target)") && says(&tree, "with uncommitted changes"), "it says what is compared with what");
    assert_eq!(words(&tree, "files-count"), "6 files");
    for file in ["src/auth/router.rs", "web/login.ts", "src/docs/login.md", "src/config/legacy.toml", "web/login.css", "web/assets/login-hero.png"] {
        assert!(has(&tree, file), "{file} is in the tree");
    }
    assert!(part(&tree, "src/auth/router.rs", "dot") && part(&tree, "web/login.ts", "dot"), "the files with threads are marked");
    assert!(!part(&tree, "src/docs/login.md", "dot") && !part(&tree, "web/login.css", "dot"));
    assert!(part(&tree, "src/docs/login.md", "badge") && part(&tree, "src/config/legacy.toml", "badge") && part(&tree, "web/login.css", "badge"), "added, deleted and renamed are told");
    assert!(has(&tree, "diff-mode") && says(&tree, "Unchanged lines open"), "layout toggle, and unchanged lines can be opened");
}

/// Threads sit under the lines they refer to; the ones that are on no line of the diff are listed in the head, never dropped;
/// next and previous walk the placed ones.
#[test]
fn threads_land_on_their_lines_the_others_are_listed_and_next_walks_them() {
    let tree = dump("review-item", None);
    assert!(has(&tree, "a.t0"), "a thread on a line of the diff is an annotation under it (the other one is further down the diff: next walks to it)");
    assert!(!has(&tree, "a.t3") && !has(&tree, "a.t5"), "the outdated one and the one written on another line are never under a line");
    assert_eq!(words(&tree, "threads-summary"), "6 unresolved review threads", "the review threads only: the sidebar and the board count the same");
    assert_eq!(words(&tree, "orphans-title"), "4 not on a line of this diff:");
    for orphan in ["orphan-1", "orphan-3", "orphan-5", "summary-0"] {
        assert!(has(&tree, orphan), "{orphan} is listed in the head");
    }
    assert!(says(&tree, "src/auth/router.rs:17 (not on a line this diff shows") && says(&tree, "src/auth/router.rs:12 (may have moved") && says(&tree, "the review") && says(&tree, "session.rs:42 (outdated"), "where each is, and why it is not under a line");
    assert!(says(&tree, "Should this keep the query string?") && says(&tree, "@ann") && says(&tree, "@bob"), "author and text");
    let tap = |t: f64| format!(r#"{{"t": {t}, "type": "tap", "key": "thread-next"}}"#);
    let walked: Vec<String> = [1, 2, 3, 4].iter().map(|n| words(&dump("review-item", Some(&format!("[{}]", (0..*n).map(|i| tap(0.4 + 0.3 * i as f64)).collect::<Vec<_>>().join(", ")))), "thread-at")).collect();
    assert_eq!(walked, ["1 of 3", "2 of 3", "3 of 3", "1 of 3"], "next goes through the placed threads (the one on a deleted line included) and wraps");
}

/// Merge is offered when the request is ready and not otherwise; it asks first, naming the request.
#[test]
fn merge_is_offered_on_the_surface_only_when_ready_and_asks_first() {
    assert!(!has(&dump("review-item", None), "item-merge"), "comments: not mergeable");
    let ready = r#"[{"t": 0.3, "type": "key", "name": "1", "ctrl": true}]"#;
    assert!(has(&dump("review-item", Some(ready)), "item-merge"), "ready: offered");
    let asked = dump("review-item", Some(r#"[{"t": 0.3, "type": "key", "name": "1", "ctrl": true}, {"t": 0.9, "type": "tap", "key": "item-merge"}]"#));
    assert!(has(&asked, "confirm-ok") && says(&asked, "#214"), "it asks first, naming the request");
    let again = dump("review-item", Some(r#"[{"t": 0.3, "type": "key", "name": "1", "ctrl": true}, {"t": 0.7, "type": "key", "name": "2", "ctrl": true}]"#));
    assert!(!has(&again, "item-merge"), "comments again take it away");
}

/// A work item with no request yet still has its diff; a failed fetch is said in the head; nothing changed, a missing
/// worktree and a failure to compare each say what happened (and the threads stay listed).
#[test]
fn no_request_a_fetch_error_and_the_other_outcomes_are_defined_and_visible() {
    let none = dump("review-item-norequest", None);
    assert_eq!(words(&none, "item-request"), "No request yet");
    assert!(says(&none, "No request yet, so no review threads") && has(&none, "item-tree") && has(&none, "src/auth/router.rs") && !has(&none, "item-merge"), "the diff is there without a request");
    let error = dump("review-item-error", None);
    assert!(says(&error, "The request could not be read: `gh` is not logged in") && has(&error, "item-tree"), "the error in the head, the diff still shown");
    assert!(says(&error, "review threads could not be read"));
    let empty = dump("review-item-empty", None);
    assert_eq!(words(&empty, "item-notice-title"), "Nothing changed");
    assert!(!has(&empty, "item-tree") && has(&empty, "orphan-0") && has(&empty, "orphan-4"), "no diff: every thread is listed in the head");
    assert_eq!(words(&dump("review-item-missing", None), "item-notice-title"), "The worktree is gone");
    assert!(says(&dump("review-item-missing", None), "/work/rundr-wt-11 does not exist any more"));
}

/// A change of two hundred files is a tree you scroll; the counts are of all of them.
#[test]
fn two_hundred_changed_files_are_one_file_tree() {
    let tree = dump("review-item-files", None);
    assert_eq!(words(&tree, "files-count"), "206 files");
    assert_eq!(words(&tree, "files-changes"), "+612 \u{2212}209");
    assert!(rect(&tree, "item-tree")[3] > 300.0);
}

/// Selected lines open a note field; pressing Send empties the field and the selection and the surface says so; Cancel drops the selection.
/// A scene has no core and sends nothing, so what is sent (the message) is checked where it is made: `lead.rs`'s
/// `a_note_for_the_worker_names_the_lines_and_is_never_typed_into_a_shell` and `item_review.rs`'s message tests.
#[test]
fn pressing_send_empties_the_note_field_and_the_selection_and_the_surface_says_so() {
    let none = dump("review-item", None);
    assert!(!has(&none, "item-composer"), "no selection, no note field");
    let tree = dump("review-item-note", None);
    assert!(has(&tree, "item-composer") && has(&tree, "note-input") && has(&tree, "note-send") && has(&tree, "note-cancel"));
    assert_eq!(words(&tree, "note-where"), "src/auth/router.rs \u{b7} lines 7\u{2013}9");
    assert!(!has(&tree, "note-not-running") && !has(&tree, "note-error"), "the worker's agent runs");
    let sent = dump("review-item-note", Some(r#"[{"t": 0.5, "type": "tap", "key": "note-send"}]"#));
    assert_eq!(words(&sent, "note-sent"), "Sent to the worker.");
    assert!(!has(&sent, "item-composer"), "the selection and the note are gone");
    let cancelled = dump("review-item-note", Some(r#"[{"t": 0.5, "type": "tap", "key": "note-cancel"}]"#));
    assert!(!has(&cancelled, "item-composer") && !has(&cancelled, "note-sent"));
}

/// The memory view lists MEMORY.md, USER.md and the days newest first, renders Markdown, says "nothing written yet", and offers
/// the editor only when `$EDITOR` is set.
#[test]
fn the_memory_view_renders_the_notes_and_offers_the_editor_only_with_editor_set() {
    let tree = dump_env("memory", None, &[("EDITOR", ""), ("VISUAL", "")]);
    assert!(says(&tree, "How to work here") && says(&tree, "Workers report with") && !says(&tree, "Prefers"), "MEMORY.md is shown first, rendered");
    let docs: Vec<&str> = ["memory-doc-MEMORY.md", "memory-doc-USER.md", "memory-doc-2026-11-11", "memory-doc-2026-11-10", "memory-doc-2026-11-09"].to_vec();
    let tops: Vec<f64> = docs.iter().map(|k| rect(&tree, k)[1]).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "the project's file, the shared one, then the days newest first: {tops:?}");
    assert!(!has(&tree, "memory-edit"), "no editor set: no action");
    assert!(has(&dump_env("memory", None, &[("EDITOR", "vim"), ("VISUAL", "")]), "memory-edit"), "EDITOR");
    assert!(has(&dump_env("memory", None, &[("EDITOR", ""), ("VISUAL", "code -w")]), "memory-edit"), "VISUAL first, with arguments");
    let day = dump_env("memory", Some(r#"[{"t": 0.4, "type": "tap", "key": "memory-doc-2026-11-11"}]"#), &[]);
    assert!(says(&day, "Review asked for 3 changes"));
    let empty = dump_env("memory", Some(r#"[{"t": 0.4, "type": "tap", "key": "memory-doc-2026-11-09"}]"#), &[]);
    assert_eq!(words(&empty, "memory-nothing"), "Nothing written yet.");
    let user = dump_env("memory", Some(r#"[{"t": 0.4, "type": "tap", "key": "memory-doc-USER.md"}]"#), &[]);
    assert!(says(&user, "Prefers short answers"));
}

/// The project settings dialog says which setting is in force, and a project's own setting replaces the global one in what it says.
#[test]
fn the_project_settings_dialog_says_which_setting_is_in_force() {
    let tree = dump("project-settings", None);
    assert_eq!(words(&tree, "project-agent-caption"), "In force: omp (this project\u{2019}s setting)".replace('\u{2019}', "'"));
    assert_eq!(words(&tree, "project-merge-caption"), "In force: may not merge (this project's setting)");
    assert!(words(&tree, "project-base-caption").contains("repository's default branch"), "no base of its own: the repository's");
    // Back to the global agent, and allow merging: the captions follow.
    let (ax, ay) = centre_of(&tree, "project-agent", "segment0");
    let (mx, my) = centre_of(&tree, "project-merge", "segment1");
    let script = format!(r#"[{{"t": 0.4, "type": "tap", "x": {ax}, "y": {ay}}}, {{"t": 0.8, "type": "tap", "x": {mx}, "y": {my}}}]"#);
    let changed = dump("project-settings", Some(&script));
    assert_eq!(words(&changed, "project-agent-caption"), "In force: Claude Code (the global setting)");
    assert_eq!(words(&changed, "project-merge-caption"), "In force: may merge when a request is ready (this project's setting)");
}

/// Every space row shows herdr-app's avatar: the colour its rule gives that space (the six hues in order, the home folder's `~` none
/// of its own, so the first hue and no turn of the palette taken) and the upper-cased first character of its name.
/// The expected hues are the output of herdr-app's own pass (`defaults/mods/spaces/main.js`) over these spaces, run with bun.
#[test]
fn space_avatars_have_herdr_apps_colours_and_letters() {
    let tree = dump("avatars", None);
    let want = [
        ("sp1", "#22a99aff", "N"),
        ("sp2", "#e3814fff", "A"),
        ("sp3", "#5b8defff", "D"),
        ("sp4", "#8b7cf6ff", "\u{c9}"),
        ("sp5", "#3fae6aff", "\u{65e5}"),
        ("sp6", "#22a99aff", "~"),
        ("sp7", "#d9649aff", "W"),
        ("sp8", "#22a99aff", "O"),
        ("sp9", "#e3814fff", "SS"),
    ];
    for (space, fill, letter) in want {
        let key = format!("avatar-{space}");
        let avatar = elements(&tree).iter().find(|e| e["key"] == key.as_str()).unwrap_or_else(|| panic!("no {key}"));
        assert_eq!(avatar["fill"], fill, "{space}: colour");
        let path = avatar["path"].as_str().unwrap();
        let said = elements(&tree).iter().find(|e| e["text"].is_string() && e["path"].as_str().is_some_and(|p| p.starts_with(path) && p != path)).map(|e| e["text"].as_str().unwrap());
        assert_eq!(said, Some(letter), "{space}: letter");
        assert!(rect(&tree, &format!("space-{space}"))[0] <= rect(&tree, &key)[0], "{space}: the avatar is in its row");
    }
}
