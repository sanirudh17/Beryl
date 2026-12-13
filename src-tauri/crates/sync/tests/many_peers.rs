// SPDX-License-Identifier: AGPL-3.0-only
//! A busy localhost room (D-203): a host and two guests edit at the same moment, one of them through
//! an agent, and a task goes from the host's board to the guest's agent. Every copy must end up
//! the same with nothing lost, and no peer's edits may block or undo another's.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use beryl_core::model::FrameBox;
use beryl_core::ops::{Op, OpsRequest, Position};
use beryl_core::project::Project;
use beryl_core::tasks::{self, Task, TaskStatus};
use beryl_sync::{GuestConfig, HostConfig, Role, RoomGuest, RoomHost};
use tempfile::tempdir;

type Store = Arc<Mutex<Project>>;

async fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let deadline = tokio::time::Instant::now() + timeout;
    while tokio::time::Instant::now() < deadline {
        if cond() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    cond()
}

fn insert(store: &Store, page: &str, frame: &str, html: String, origin: &str) {
    store
        .lock()
        .unwrap()
        .apply_ops(
            page,
            &OpsRequest {
                frame: frame.to_owned(),
                rev: None,
                ops: vec![Op::InsertHtml { parent: frame.to_owned(), html, position: Position::Last }],
                mutation_id: None,
            },
            origin,
        )
        .unwrap();
}

async fn guest(store: Store, id: &str, invite: beryl_sync::InviteLink) -> RoomGuest<Mutex<Project>> {
    RoomGuest::join(
        store,
        GuestConfig {
            peer_id: id.into(),
            display_name: id.into(),
            colour: "#0ca678".into(),
            invite,
            prefer_relay: false,
            webrtc_loopback: true,
        },
    )
    .await
    .unwrap()
    .0
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn three_peers_and_an_agent_edit_at_once_and_converge() {
    let dirs = [tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap()];
    let mut proj = Project::create(dirs[0].path(), "Busy room").unwrap();
    let page = proj.pages()[0].id.clone();
    let left = proj
        .create_frame(&page, "user:host", Some("Left"), FrameBox { x: 0.0, y: 0.0, w: 800.0, h: 600.0 })
        .unwrap();
    let right = proj
        .create_frame(&page, "user:host", Some("Right"), FrameBox { x: 900.0, y: 0.0, w: 800.0, h: 600.0 })
        .unwrap();
    let pid = proj.info().id;
    let host_store: Store = Arc::new(Mutex::new(proj));
    let a_store: Store = Arc::new(Mutex::new(Project::create_blank(dirs[1].path(), "Busy room", &pid).unwrap()));
    let b_store: Store = Arc::new(Mutex::new(Project::create_blank(dirs[2].path(), "Busy room", &pid).unwrap()));

    let (host, _ev) = RoomHost::start(
        host_store.clone(),
        HostConfig {
            room_id: "busy-room".into(),
            peer_id: "peer-host".into(),
            display_name: "Host".into(),
            colour: "#2068cb".into(),
            default_role: Role::Edit,
            allow_save_copy: false,
            lan_bind: "127.0.0.1:0".parse().unwrap(),
            advertise_mdns: false,
            relay_url: None,
            webrtc_loopback: true,
        },
    )
    .await
    .unwrap();
    let invite = host.invite_link(Role::Edit);
    let _alice = guest(a_store.clone(), "peer-alice", invite.clone()).await;
    let _bob = guest(b_store.clone(), "peer-bob", invite).await;
    let synced = |s: &Store| s.lock().unwrap().html(&page, &right, false).is_ok();
    assert!(
        wait_until(Duration::from_secs(5), || synced(&a_store) && synced(&b_store)).await,
        "both guests receive the page"
    );

    // The host queues a card for whichever agent picks it up.
    host_store
        .lock()
        .unwrap()
        .put_task(
            Task {
                id: "card-1".into(),
                title: "Pricing section".into(),
                brief: String::new(),
                status: TaskStatus::Queued,
                page: Some(page.clone()),
                agent: None,
                role: None,
                group: None,
                assignee: None,
                owner: None,
                owner_peer: None,
                runner: None,
                slot: None,
                result: vec![],
                note: None,
                attempts: 0,
                created: 1,
                updated: 1,
            },
            "user:host",
        )
        .unwrap();

    // Everyone at once: the host and Alice type into the left frame, Bob's agent builds in the right.
    let n = 12;
    let (h, a, b) = (host_store.clone(), a_store.clone(), b_store.clone());
    let (pg1, pg2, pg3) = (page.clone(), page.clone(), page.clone());
    let (l1, l2, r1) = (left.clone(), left.clone(), right.clone());
    let writers = [
        tokio::spawn(async move {
            for i in 0..n {
                insert(&h, &pg1, &l1, format!("<p>host-{i}</p>"), "user:host");
                tokio::time::sleep(Duration::from_millis(7)).await;
            }
        }),
        tokio::spawn(async move {
            for i in 0..n {
                insert(&a, &pg2, &l2, format!("<p>alice-{i}</p>"), "user:alice");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }),
        tokio::spawn(async move {
            for i in 0..n {
                insert(&b, &pg3, &r1, format!("<p>agent-{i}</p>"), "agent:claude-bob");
                tokio::time::sleep(Duration::from_millis(6)).await;
            }
        }),
    ];
    for w in writers {
        w.await.unwrap();
    }

    // Bob's agent takes the card once it has arrived, and finishes it.
    assert!(
        wait_until(Duration::from_secs(5), || b_store.lock().unwrap().task("card-1").is_some()).await,
        "the host's card reaches Bob"
    );
    {
        let mut p = b_store.lock().unwrap();
        p.move_task("card-1", "agent:claude-bob", |t, now| tasks::claim(t, "agent:claude-bob", now)).unwrap();
        p.move_task("card-1", "agent:claude-bob", |t, now| {
            tasks::complete(t, "agent:claude-bob", vec![right.clone()], Some("Built".into()), false, now)
        })
        .unwrap();
    }

    let html = |s: &Store| {
        let mut p = s.lock().unwrap();
        (p.html(&page, &left, false).unwrap(), p.html(&page, &right, false).unwrap())
    };
    let all_there = |s: &Store| {
        let (l, r) = html(s);
        (0..n).all(|i| {
            l.contains(&format!(">host-{i}<")) && l.contains(&format!(">alice-{i}<")) && r.contains(&format!(">agent-{i}<"))
        })
    };
    assert!(
        wait_until(Duration::from_secs(10), || all_there(&host_store) && all_there(&a_store) && all_there(&b_store)).await,
        "every edit from every peer reaches every copy"
    );
    assert!(
        wait_until(Duration::from_secs(5), || {
            html(&host_store) == html(&a_store) && html(&a_store) == html(&b_store)
        })
        .await,
        "all three copies converge to the same document"
    );
    // Nobody's edits landed twice.
    let (l, r) = html(&host_store);
    assert_eq!(l.matches(">host-0<").count(), 1);
    assert_eq!(l.matches(">alice-0<").count(), 1);
    assert_eq!(r.matches(">agent-0<").count(), 1);
    // The card is done everywhere, credited to Bob's agent.
    assert!(
        wait_until(Duration::from_secs(5), || {
            [&host_store, &a_store].iter().all(|s| {
                s.lock().unwrap().task("card-1").is_some_and(|t| {
                    t.status == TaskStatus::Done && t.assignee.as_deref() == Some("agent:claude-bob")
                })
            })
        })
        .await,
        "the finished card shows on the host's and Alice's boards"
    );
}
