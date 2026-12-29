//! Read-only check against the real router: automatic login with the saved account, WAN status, logout.
//! It sends no reconnect and no reboot, so the internet stays up. Prints no account data.

use std::time::{Duration, Instant};

use changeip::huawei::{Client, Pace, Session};
use changeip::router::RouterSession;
use changeip::storage::Storage;
use changeip::{data_dir, trace, win};

fn main() -> Result<(), String> {
    let ip = trace::check(Duration::from_secs(5));
    println!("public IP   : {} {} {} ms {}", ip.ip, ip.colo, ip.latency_ms, ip.error);

    let settings = Storage::open(&data_dir())?.settings();
    let host = match settings.router_host() {
        "" => win::default_gateway(),
        host => host.to_owned(),
    };
    let session = Session::start(Pace::default(), || {});
    let started = Instant::now();
    let login = session.auto_login(&host, settings.router_user(), settings.router_pass());
    println!("login       : {login:?} in {:.1}s", started.elapsed().as_secs_f32());
    if login.is_ok() {
        println!("status      : {}", session.status(&host));
        println!("WAN address : {}", if session.wan_ip().is_some() { "read" } else { "not found" });
        println!("heartbeat   : {}", if session.expired() { "session ended" } else { "alive" });
        session.logout();
        println!("logged out  : {}", session.status(&host)["logged_in"] == false);
    }
    session.stop();
    let state = Client::new(&host, Pace::default()).login_state();
    println!("failed logins on the router: {:?}", state.map(|s| (s.failures, s.lock_after)).ok());
    Ok(())
}
