//! Spike: write and read a per-device JSONL journal in the app's iCloud container.
//!
//! Each launch appends one line to `journal/<device>.jsonl`, lists every journal
//! file (asking iCloud to download the missing ones), then waits until the
//! system reports this device's file as uploaded.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{
    NSDate, NSFileManager, NSISO8601DateFormatter, NSNumber, NSProcessInfo, NSString, NSURL,
    NSURLResourceKey, NSURLUbiquitousItemDownloadingStatusCurrent,
    NSURLUbiquitousItemDownloadingStatusKey, NSURLUbiquitousItemIsUploadedKey,
    NSURLUbiquitousItemIsUploadingKey, NSURLUbiquitousItemUploadingErrorKey, NSUUID,
};

const UPLOAD_TIMEOUT: Duration = Duration::from_secs(120);

fn main() {
    let fm = NSFileManager::defaultManager();

    if fm.ubiquityIdentityToken().is_none() {
        fail("aucun compte iCloud actif (ou iCloud Drive désactivé)");
    }

    // `None` = first container listed in the entitlements. Apple recommends calling
    // this off the main thread because it can block; fine for a spike.
    let Some(container) = fm.URLForUbiquityContainerIdentifier(None) else {
        fail("URLForUbiquityContainerIdentifier a renvoyé nil (entitlements ou profil manquant ?)");
    };
    let container = path_of(&container);
    println!("conteneur : {}", container.display());

    let journal = container.join("journal");
    fs::create_dir_all(&journal).unwrap_or_else(|e| fail(&format!("création de journal/ : {e}")));

    let own_file = journal.join(format!("{}.jsonl", device_name()));
    append_entry(&own_file);
    println!("ligne ajoutée à {}", own_file.display());

    println!("\njournaux :");
    for entry in fs::read_dir(&journal).expect("lecture de journal/") {
        list_journal_file(&fm, &entry.expect("entrée de journal/").path());
    }

    wait_for_upload(&own_file);
}

fn append_entry(file: &Path) {
    let date = NSISO8601DateFormatter::new().stringFromDate(&NSDate::now());
    let id = NSUUID::new().UUIDString();
    let line = serde_json::json!({ "date": date.to_string(), "id": id.to_string() });
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .unwrap_or_else(|e| fail(&format!("ouverture de {} : {e}", file.display())));
    writeln!(f, "{line}").expect("écriture de la ligne");
}

fn list_journal_file(fm: &NSFileManager, path: &Path) {
    let name = path.file_name().unwrap().to_string_lossy();
    // Older systems (and iOS) show files not yet downloaded as `.<name>.icloud`
    // placeholders; recent macOS shows them under their real name as dataless files.
    let real = match name.strip_prefix('.').and_then(|n| n.strip_suffix(".icloud")) {
        Some(real) => path.with_file_name(real),
        None => path.to_path_buf(),
    };
    if real.extension().is_none_or(|e| e != "jsonl") {
        return;
    }

    let url = file_url(&real);
    let status = resource(&url, unsafe { NSURLUbiquitousItemDownloadingStatusKey })
        .and_then(|v| v.downcast::<NSString>().ok());
    let current = unsafe { NSURLUbiquitousItemDownloadingStatusCurrent };
    let downloaded = status.as_deref().is_some_and(|s| s.isEqualToString(current));

    if downloaded {
        let text = fs::read_to_string(&real).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        println!(
            "  {} : {} lignes, dernière = {}",
            real.display(),
            lines.len(),
            lines.last().unwrap_or(&"-")
        );
    } else {
        match fm.startDownloadingUbiquitousItemAtURL_error(&url) {
            Ok(()) => println!("  {} : pas encore local, téléchargement demandé", real.display()),
            Err(e) => println!("  {} : startDownloading a échoué : {e}", real.display()),
        }
    }
}

fn wait_for_upload(file: &Path) {
    let url = file_url(file);
    let start = Instant::now();
    println!("\nattente de NSURLUbiquitousItemIsUploadedKey pour {} ...", file.display());
    loop {
        // Resource values are cached per NSURL instance; drop the cache to see changes.
        url.removeAllCachedResourceValues();
        let uploaded = bool_resource(&url, unsafe { NSURLUbiquitousItemIsUploadedKey });
        let uploading = bool_resource(&url, unsafe { NSURLUbiquitousItemIsUploadingKey });
        let error = resource(&url, unsafe { NSURLUbiquitousItemUploadingErrorKey });
        let t = start.elapsed().as_secs();
        println!("  t={t:>3}s isUploaded={uploaded:?} isUploading={uploading:?}");
        if let Some(error) = error {
            fail(&format!("erreur d'envoi : {error:?}"));
        }
        if uploaded == Some(true) {
            println!("OK : fichier envoyé sur iCloud");
            return;
        }
        if start.elapsed() > UPLOAD_TIMEOUT {
            fail("toujours pas envoyé après le délai");
        }
        sleep(Duration::from_secs(2));
    }
}

fn device_name() -> String {
    let host = NSProcessInfo::processInfo().hostName().to_string();
    let name = host.strip_suffix(".local").unwrap_or(&host);
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' })
        .collect()
}

fn resource(url: &NSURL, key: &NSURLResourceKey) -> Option<Retained<AnyObject>> {
    let mut value = None;
    unsafe { url.getResourceValue_forKey_error(&mut value, key) }.ok()?;
    value
}

fn bool_resource(url: &NSURL, key: &NSURLResourceKey) -> Option<bool> {
    resource(url, key)?.downcast::<NSNumber>().ok().map(|n| n.boolValue())
}

fn file_url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

fn path_of(url: &NSURL) -> PathBuf {
    PathBuf::from(url.path().expect("URL de fichier").to_string())
}

fn fail(msg: &str) -> ! {
    eprintln!("ERREUR : {msg}");
    std::process::exit(1);
}
