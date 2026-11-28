//! The kept profile survives a restart: `SET STATLINE CUSTOM` keeps its template only in the
//! account's profile (`character_profiles.statfmt`), the mode on the character row. A server
//! that came back without the profiles in memory gave such a character an empty prompt, and
//! a client waiting for the prompt timed out logging in.

use crate::common;

use common::stock::{WAIT, aldric_db, login_to_menu, quit_to_menu, start};
use silvermere_testkit::TelnetClient;

/// What `[HP=%h/%H kept]:` expands to.
const KEPT_PROMPT: &str = r"\[HP=\d+/\d+ kept\]:";

#[tokio::test]
async fn custom_statline_survives_a_restart() {
    let (_dir, url) = aldric_db();
    let r = start(&url).await;
    let mut c = TelnetClient::connect(r.telnet_addr).await.unwrap();
    login_to_menu(&mut c, "Aldric", "aldric1").await;
    c.send_line("E").await.unwrap();
    c.until(r"\[HP=-?\d+[^\]\n]*\]:", WAIT).await.unwrap();
    c.send_line("set statline custom [HP=%h/%H kept]:")
        .await
        .unwrap();
    c.until(KEPT_PROMPT, WAIT).await.unwrap();
    quit_to_menu(&mut c, &r.to_engine, "Aldric").await;
    c.disconnect().await;
    r.stop().await.unwrap();

    // the same database, a new server
    let r = start(&url).await;
    let mut c = TelnetClient::connect(r.telnet_addr).await.unwrap();
    login_to_menu(&mut c, "Aldric", "aldric1").await;
    let at = c.position();
    c.send_line("E").await.unwrap();
    let got = c.until(KEPT_PROMPT, WAIT).await;
    assert!(
        got.is_ok(),
        "no custom prompt after the restart: {:?}",
        c.plain_from(at)
    );
    r.stop().await.unwrap();
}
