use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSString, NSURLResponse, NSURLSession,
    NSURL,
};
use serde_json::Value;

/// GET, or POST when there is a body. `token` is a Firebase ID token.
pub fn request(
    url: &str,
    token: &str,
    body: Option<Value>,
    done: impl Fn(Result<Vec<u8>, u16>) + Send + Sync + 'static,
) {
    let auth = (!token.is_empty()).then(|| ("Authorization", format!("Bearer {token}")));
    let method = if body.is_some() { "POST" } else { "GET" };
    send(method, url, auth.as_slice(), body, 25., done);
}

pub fn send(
    method: &str,
    url: &str,
    headers: &[(&str, String)],
    body: Option<Value>,
    timeout: f64,
    done: impl Fn(Result<Vec<u8>, u16>) + Send + Sync + 'static,
) {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        done(Err(0));
        return;
    };
    let req = NSMutableURLRequest::requestWithURL(&url);
    req.setTimeoutInterval(timeout);
    req.setHTTPMethod(&NSString::from_str(method));
    for (name, value) in headers {
        req.setValue_forHTTPHeaderField(
            Some(&NSString::from_str(value)),
            &NSString::from_str(name),
        );
    }
    if let Some(json) = body {
        req.setValue_forHTTPHeaderField(
            Some(&NSString::from_str("application/json")),
            &NSString::from_str("Content-Type"),
        );
        req.setHTTPBody(Some(&NSData::with_bytes(json.to_string().as_bytes())));
    }
    let done = std::sync::Arc::new(done);
    let callback = RcBlock::new(
        move |data: *mut NSData, resp: *mut NSURLResponse, _err: *mut NSError| {
            // NSURLSession owns the pointers during this block. Only owned bytes leave it.
            let status = unsafe { resp.as_ref() }
                .and_then(|r| r.downcast_ref::<NSHTTPURLResponse>())
                .map(|r| r.statusCode() as u16)
                .unwrap_or(0);
            let result = match unsafe { data.as_ref() } {
                Some(bytes) if (200..300).contains(&status) && bytes.len() <= 12 * 1024 * 1024 => {
                    Ok(bytes.to_vec())
                }
                _ => Err(status),
            };
            let done = done.clone();
            DispatchQueue::main().exec_async(move || done(result));
        },
    );
    // The session copies the completion block. All captured state is Send + Sync.
    unsafe { NSURLSession::sharedSession().dataTaskWithRequest_completionHandler(&req, &callback) }
        .resume();
}
