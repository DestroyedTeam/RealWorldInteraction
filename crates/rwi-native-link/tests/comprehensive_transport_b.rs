//! Offline transport, framing and paired-device boundary matrix.
use rwi_native_link::wire::{read_frame, read_raw_frame};
use tokio::io::BufReader;
#[tokio::test]
async fn native_frame_case_0() {
    let raw = "{\"ok\":true}\n".as_bytes().to_vec();
    let out = read_frame(&mut BufReader::new(raw.as_slice()), 4096).await;
    assert!(out.is_ok());
}

#[tokio::test]
async fn native_frame_case_1() {
    let raw = "{\"n\":1}\r\n".as_bytes().to_vec();
    let out = read_frame(&mut BufReader::new(raw.as_slice()), 4096).await;
    assert!(out.is_ok());
}

#[tokio::test]
async fn native_frame_case_2() {
    let raw = "{\"text\":\"中文\"}\n".as_bytes().to_vec();
    let out = read_frame(&mut BufReader::new(raw.as_slice()), 4096).await;
    assert!(out.is_ok());
}

#[tokio::test]
async fn native_frame_case_3() {
    let raw = "{\"array\":[]}\n".as_bytes().to_vec();
    let out = read_frame(&mut BufReader::new(raw.as_slice()), 4096).await;
    assert!(out.is_ok());
}

#[tokio::test]
async fn native_frame_case_4() {
    let raw = "{\"pad\":\"xxxxxxxxxx\"}\n".as_bytes().to_vec();
    let out = read_frame(&mut BufReader::new(raw.as_slice()), 4096).await;
    assert!(out.is_ok());
}

#[tokio::test]
async fn native_frame_case_5() {
    let raw = "[]\n".as_bytes().to_vec();
    let out = read_frame(&mut BufReader::new(raw.as_slice()), 4096).await;
    assert!(out.is_err());
}

#[tokio::test]
async fn native_frame_case_6() {
    let raw = "null\n".as_bytes().to_vec();
    let out = read_frame(&mut BufReader::new(raw.as_slice()), 4096).await;
    assert!(out.is_err());
}

#[tokio::test]
async fn native_frame_case_7() {
    let raw = "123\n".as_bytes().to_vec();
    let out = read_frame(&mut BufReader::new(raw.as_slice()), 4096).await;
    assert!(out.is_err());
}

#[tokio::test]
async fn native_frame_case_8() {
    let raw = "broken\n".as_bytes().to_vec();
    let out = read_frame(&mut BufReader::new(raw.as_slice()), 4096).await;
    assert!(out.is_err());
}

#[tokio::test]
async fn native_frame_case_9() {
    let raw = "{\"unterminated\"".as_bytes().to_vec();
    let out = read_frame(&mut BufReader::new(raw.as_slice()), 4096).await;
    assert!(out.is_err());
}

#[tokio::test]
async fn native_raw_frame_case_0() {
    let raw = "".as_bytes().to_vec();
    let out = read_raw_frame(&mut BufReader::new(raw.as_slice()), 64).await;
    if raw.is_empty() {
        assert!(out.unwrap().is_none());
    } else if raw.contains(&b"\n"[0]) {
        assert!(out.is_ok());
    } else {
        assert!(out.is_err());
    }
}

#[tokio::test]
async fn native_raw_frame_case_1() {
    let raw = "{\"x\":1}".as_bytes().to_vec();
    let out = read_raw_frame(&mut BufReader::new(raw.as_slice()), 64).await;
    if raw.is_empty() {
        assert!(out.unwrap().is_none());
    } else if raw.contains(&b"\n"[0]) {
        assert!(out.is_ok());
    } else {
        assert!(out.is_err());
    }
}

#[tokio::test]
async fn native_raw_frame_case_2() {
    let raw = "{\"x\":1}\n".as_bytes().to_vec();
    let out = read_raw_frame(&mut BufReader::new(raw.as_slice()), 64).await;
    if raw.is_empty() {
        assert!(out.unwrap().is_none());
    } else if raw.contains(&b"\n"[0]) {
        assert!(out.is_ok());
    } else {
        assert!(out.is_err());
    }
}

#[tokio::test]
async fn native_raw_frame_case_3() {
    let raw = "abc".as_bytes().to_vec();
    let out = read_raw_frame(&mut BufReader::new(raw.as_slice()), 64).await;
    if raw.is_empty() {
        assert!(out.unwrap().is_none());
    } else if raw.contains(&b"\n"[0]) {
        assert!(out.is_ok());
    } else {
        assert!(out.is_err());
    }
}

#[tokio::test]
async fn native_raw_frame_case_4() {
    let raw = "abc\n".as_bytes().to_vec();
    let out = read_raw_frame(&mut BufReader::new(raw.as_slice()), 64).await;
    if raw.is_empty() {
        assert!(out.unwrap().is_none());
    } else if raw.contains(&b"\n"[0]) {
        assert!(out.is_ok());
    } else {
        assert!(out.is_err());
    }
}

#[tokio::test]
async fn native_raw_frame_case_5() {
    let raw = "{\"x\":1}\ntrailing\n".as_bytes().to_vec();
    let out = read_raw_frame(&mut BufReader::new(raw.as_slice()), 64).await;
    if raw.is_empty() {
        assert!(out.unwrap().is_none());
    } else if raw.contains(&b"\n"[0]) {
        assert!(out.is_ok());
    } else {
        assert!(out.is_err());
    }
}
