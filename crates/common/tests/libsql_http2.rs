//! `connect_libsql(.., http2)`: what the client offers a server.
use std::time::Duration;

use tokio::{io::AsyncReadExt as _, net::TcpListener};

/// The ALPN list "h2, http/1.1" as a TLS `ClientHello` carries it.
const OFFERS_HTTP2: &[u8] = b"\x02h2\x08http/1.1";

/// The first bytes `connect_libsql` sends to an `https://` server.
async fn client_hello(http2: bool) -> Vec<u8> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let hello = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        // A TLS record: 5 bytes of header, the last two its length.
        let mut header = [0; 5];
        socket.read_exact(&mut header).await.unwrap();
        let mut body = vec![0; usize::from(u16::from_be_bytes([header[3], header[4]]))];
        socket.read_exact(&mut body).await.unwrap();
        body
    };
    tokio::select! {
        hello = hello => hello,
        _ = common::db::connect_libsql(&url, None, http2) => panic!("it never sent a ClientHello"),
        () = tokio::time::sleep(Duration::from_secs(10)) => panic!("no ClientHello in 10 s"),
    }
}

fn offers_http2(hello: &[u8]) -> bool {
    hello.windows(OFFERS_HTTP2.len()).any(|w| w == OFFERS_HTTP2)
}

#[tokio::test]
async fn http2_is_offered_in_the_tls_handshake_only_when_asked_for() {
    assert!(offers_http2(&client_hello(true).await));
    assert!(!offers_http2(&client_hello(false).await));
}

/// A local libsql-server: no TLS, so nothing to negotiate.
#[tokio::test]
async fn a_plain_http_server_works_with_the_setting_on_and_off() {
    let Ok(url) = std::env::var("LIBSQL_TEST_URL") else {
        eprintln!("LIBSQL_TEST_URL not set: skipping libSQL test");
        return;
    };
    let token = std::env::var("LIBSQL_TEST_AUTH_TOKEN").ok();
    for http2 in [true, false] {
        let db = common::db::connect_libsql(&url, token.as_deref(), http2)
            .await
            .unwrap();
        let mut rows = db.connect().unwrap().query("SELECT 1", ()).await.unwrap();
        let one: i64 = rows.next().await.unwrap().unwrap().get(0).unwrap();
        assert_eq!(one, 1);
        if url.starts_with("http://") {
            assert_ne!(db.stats().unwrap().http2, Some(true));
        }
    }
}
