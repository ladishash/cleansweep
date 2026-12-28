//! Who signed a program file. It is only read, not checked: a wrong answer can untick something, never tick it.
use std::path::Path;
use windows::Win32::Security::Cryptography::*;
use windows::core::HSTRING;

/// The name in the signature, such as "Valve Corp.". None without one.
pub fn signer(p: &Path) -> Option<String> {
    let name = HSTRING::from(p.as_os_str());
    let (mut store, mut msg) = (HCERTSTORE::default(), std::ptr::null_mut());
    unsafe {
        CryptQueryObject(CERT_QUERY_OBJECT_FILE, name.as_ptr() as _, CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED, CERT_QUERY_FORMAT_FLAG_BINARY, 0, None, None, None, Some(&mut store), Some(&mut msg), None).ok()?;
        let found = (|| {
            let mut len = 0;
            CryptMsgGetParam(msg, CMSG_SIGNER_CERT_INFO_PARAM, 0, None, &mut len).ok()?;
            // Numbers of 8 bytes, because Windows puts a structure with pointers in it.
            let mut info = vec![0u64; (len as usize).div_ceil(8)];
            CryptMsgGetParam(msg, CMSG_SIGNER_CERT_INFO_PARAM, 0, Some(info.as_mut_ptr() as _), &mut len).ok()?;
            let cert = CertFindCertificateInStore(store, X509_ASN_ENCODING | PKCS_7_ASN_ENCODING, 0, CERT_FIND_SUBJECT_CERT, Some(info.as_ptr() as _), None);
            if cert.is_null() { return None }
            let mut buf = [0u16; 256];
            let n = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut buf)) as usize;
            let _ = CertFreeCertificateContext(Some(cert));
            (n > 1).then(|| String::from_utf16_lossy(&buf[..n - 1]))
        })();
        let _ = CryptMsgClose(Some(msg));
        let _ = CertCloseStore(Some(store), 0);
        found
    }
}

/// Signers of the programs in a folder, without Microsoft, whose shared parts come along with many programs.
pub fn signers_in(dir: &Path, deep: usize) -> Vec<String> {
    let (mut out, mut looked) = (Vec::new(), 0);
    let mut stack = vec![(dir.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((d, depth)) = stack.pop() {
        let mut files = Vec::new();
        crate::diskmap::list(&d, |e| {
            seen += 1;
            if e.link { return }
            if e.dir { if depth < deep { stack.push((d.join(e.name), depth + 1)) } } else if e.name.to_lowercase().ends_with(".exe") { files.push(d.join(e.name)) }
        });
        for f in files {
            looked += 1;
            if let Some(s) = signer(&f).filter(|s| !s.starts_with("Microsoft") && !out.contains(s)) { out.push(s) }
            if looked >= 12 { return out }
        }
        if seen > 3_000 { break }
    }
    out
}
