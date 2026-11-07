//! Opt-in, test-binary-only actor. No crash controls or trust overrides ship.
//!
//! Optional knobs, exact spelling, unset means the reviewed row:
//! `UDM_CAMPAIGN_POLICY` = `Overwrite` (default) | `UniqueSuffix` | `Fail`
//! `UDM_CAMPAIGN_HASH` = `Blake3` (default) | `Sha256` | `Wrong` | `WrongSha256`
//! `complete` errors print `FinalizeRejected` (with `error`) and return.
//! They are not an unwrap panic. `FinalizeComplete.final_path` is the path
//! `complete` actually published, which `UniqueSuffix` changes.
use super::*;
use std::io::Write;
use std::time::Instant;

const CUTS: [&str; 5] = [
    "Prepared",
    "Renamed",
    "MetadataSynced",
    "BeforeCompletion",
    "CompletionRecorded",
];

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    bytes: u64,
    old_sha256: String,
    new_sha256: String,
    new_blake3: String,
}

fn file_hash(path: &Path, algo: hash::HashAlgo) -> String {
    let mut file = File::open(path).unwrap();
    let mut digest = hash::hasher(algo);
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        let count = file.read(&mut buffer).unwrap();
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    digest.finish_hex()
}

fn setup(root: &Path, mib: u64) {
    assert!((1..=16384).contains(&mib), "payload must be 1..16384 MiB");
    // Refuse existing directories; never overwrite a user's data or trial.
    fs::create_dir(root).expect("trial root must not already exist");
    let store = Store::open(root.join("state.redb")).unwrap();
    let mut record = TaskRecord::new(
        1,
        "https://campaign.invalid/payload",
        root,
        Some("payload.bin".into()),
    );
    record.state = TaskState::Downloading;
    record.total_size = Some(mib * 1024 * 1024);
    let mut file = File::create(record.part_path()).unwrap();
    let block = vec![b'N'; 1024 * 1024];
    let mut sha = hash::hasher(hash::HashAlgo::Sha256);
    let mut blake = hash::hasher(hash::HashAlgo::Blake3);
    for _ in 0..mib {
        file.write_all(&block).unwrap();
        sha.update(&block);
        blake.update(&block);
    }
    file.sync_all().unwrap();
    fs::write(record.final_path(), b"old-campaign-target").unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(record.final_path())
        .unwrap()
        .sync_all()
        .unwrap();
    let manifest = Manifest {
        version: 1,
        bytes: mib * 1024 * 1024,
        old_sha256: file_hash(&record.final_path(), hash::HashAlgo::Sha256),
        new_sha256: sha.finish_hex(),
        new_blake3: blake.finish_hex(),
    };
    store.save(&[record], &[], true).unwrap();
    let mut output = File::create(root.join("manifest.json")).unwrap();
    output
        .write_all(&serde_json::to_vec_pretty(&manifest).unwrap())
        .unwrap();
    output.sync_all().unwrap();
    println!(
        "UDM_CAMPAIGN {}",
        serde_json::json!({"event":"SetupComplete", "bytes":manifest.bytes})
    );
}

fn manifest(root: &Path) -> Manifest {
    let m: Manifest =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(m.version, 1);
    m
}

fn boundary(step: &str, cut: &str, mode: &str, started: Instant) {
    // stdout must be streamed to the host BEFORE power-off. No guest marker
    // write/fsync is issued at a cut, which would perturb storage ordering.
    println!(
        "UDM_CAMPAIGN {}",
        serde_json::json!({
            "event":step, "elapsed_us":started.elapsed().as_micros(),
            "held":step == cut && mode == "hold",
            "namespace_directory_sync":cfg!(unix),
        })
    );
    std::io::stdout().flush().unwrap();
    if step != cut {
        return;
    }
    match mode {
        "exit" => std::process::exit(86),
        "hold" => loop {
            std::thread::park();
        },
        _ => panic!("unknown cut mode"),
    }
}

fn campaign_policy() -> ConflictPolicy {
    // Settings default to UniqueSuffix. The reviewed campaign rows hard-coded
    // Overwrite, so a missing knob has to keep that row.
    match std::env::var("UDM_CAMPAIGN_POLICY") {
        Err(std::env::VarError::NotPresent) => ConflictPolicy::Overwrite,
        Err(error) => panic!("UDM_CAMPAIGN_POLICY is not unicode: {error}"),
        Ok(value) => match value.as_str() {
            "Overwrite" => ConflictPolicy::Overwrite,
            "UniqueSuffix" => ConflictPolicy::UniqueSuffix,
            "Fail" => ConflictPolicy::Fail,
            other => panic!(
                "unknown UDM_CAMPAIGN_POLICY {other:?}; expected Overwrite, UniqueSuffix, or Fail"
            ),
        },
    }
}

fn policy_name(policy: ConflictPolicy) -> &'static str {
    match policy {
        ConflictPolicy::Overwrite => "Overwrite",
        ConflictPolicy::UniqueSuffix => "UniqueSuffix",
        ConflictPolicy::Fail => "Fail",
    }
}

/// Last hex digit flipped. The length stays legal for `ExpectedHash::new`,
/// and the value cannot match the manifest digest recovery checks.
fn corrupt_digest(hex: &str) -> String {
    assert!(
        !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()),
        "manifest digest is not hex"
    );
    let mut out = hex.to_string();
    let last = out.pop().unwrap();
    out.push(if last == '0' { '1' } else { '0' });
    assert_ne!(out, hex);
    out
}

struct CampaignHash {
    name: &'static str,
    content: ExpectedHash,
}

fn campaign_hash(manifest: &Manifest) -> CampaignHash {
    let value = match std::env::var("UDM_CAMPAIGN_HASH") {
        Err(std::env::VarError::NotPresent) => "Blake3".to_string(),
        Err(error) => panic!("UDM_CAMPAIGN_HASH is not unicode: {error}"),
        Ok(value) => value,
    };
    let (name, algo, hex) = match value.as_str() {
        "Blake3" => (
            "Blake3",
            hash::HashAlgo::Blake3,
            manifest.new_blake3.clone(),
        ),
        "Sha256" => (
            "Sha256",
            hash::HashAlgo::Sha256,
            manifest.new_sha256.clone(),
        ),
        // `Wrong` corrupts the default algorithm. `WrongSha256` is the negative
        // supplied-SHA-256 row; one exclusive knob cannot say both.
        "Wrong" => (
            "Wrong",
            hash::HashAlgo::Blake3,
            corrupt_digest(&manifest.new_blake3),
        ),
        "WrongSha256" => (
            "WrongSha256",
            hash::HashAlgo::Sha256,
            corrupt_digest(&manifest.new_sha256),
        ),
        other => panic!(
            "unknown UDM_CAMPAIGN_HASH {other:?}; expected Blake3, Sha256, Wrong, or WrongSha256"
        ),
    };
    CampaignHash {
        name,
        content: ExpectedHash::new(algo, hex).expect("campaign digest length"),
    }
}

fn emit_campaign(value: serde_json::Value) {
    println!("UDM_CAMPAIGN {value}");
    std::io::stdout().flush().unwrap();
}

fn run_trial(root: &Path, cut: &str, mode: &str) {
    assert!(CUTS.contains(&cut));
    assert!(matches!(mode, "exit" | "hold"));
    let m = manifest(root);
    let policy = campaign_policy();
    let selected = campaign_hash(&m);
    let store = Store::open(root.join("state.redb")).unwrap();
    let mut record = store.get_task(1).unwrap().unwrap();
    assert!(
        record.finalization.is_none(),
        "do not rerun a cut on a used trial"
    );
    let mut segments = store.get_segments(1).unwrap();
    let file = open_regular(&record.part_path(), true).unwrap();
    let started = Instant::now();
    assert_eq!(
        file_hash(&record.final_path(), hash::HashAlgo::Sha256),
        m.old_sha256
    );
    assert_eq!(
        file_hash(&record.part_path(), hash::HashAlgo::Blake3),
        m.new_blake3
    );
    boundary("IntegrityVerified", cut, mode, started);
    let source = record.part_path();
    let target = record.final_path();
    match complete(
        &store,
        &mut record,
        &mut segments,
        &source,
        &target,
        policy,
        selected.content,
        &file,
        |step| {
            boundary(&format!("{step:?}"), cut, mode, started);
            Ok(())
        },
    ) {
        Ok(final_path) => {
            // Printed before the CompletionRecorded cut: that cut exits 86
            // inside `boundary` and would otherwise hide the resolved path.
            emit_campaign(serde_json::json!({
                "event": "FinalizeComplete",
                "cut": cut,
                "elapsed_us": started.elapsed().as_micros(),
                "policy": policy_name(policy),
                "hash": selected.name,
                "final_path": final_path.display().to_string(),
            }));
            boundary("CompletionRecorded", cut, mode, started);
            panic!("cut was not reached");
        }
        Err(error) => {
            emit_campaign(serde_json::json!({
                "event": "FinalizeRejected",
                "cut": cut,
                "elapsed_us": started.elapsed().as_micros(),
                "policy": policy_name(policy),
                "hash": selected.name,
                "error": error.to_string(),
            }));
        }
    }
}

fn recover_trial(root: &Path) {
    let m = manifest(root);
    let store = Store::open(root.join("state.redb")).unwrap();
    let started = Instant::now();
    store.recover_finalizations().unwrap();
    let recovered_us = started.elapsed().as_micros();
    let first = store.get_task(1).unwrap().unwrap();
    assert_eq!(first.state, TaskState::Completed);
    assert_eq!(fs::metadata(first.final_path()).unwrap().len(), m.bytes);
    assert_eq!(
        file_hash(&first.final_path(), hash::HashAlgo::Sha256),
        m.new_sha256
    );
    let identity = identity_at(&first.final_path()).unwrap();
    store.recover_finalizations().unwrap();
    let second = store.get_task(1).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&first).unwrap(),
        serde_json::to_value(&second).unwrap()
    );
    assert_eq!(identity, identity_at(&second.final_path()).unwrap());
    assert!(!second.part_path().exists());
    println!(
        "UDM_CAMPAIGN {}",
        serde_json::json!({"event":"RecoveryVerified", "recovery_us":recovered_us,
        "bytes":m.bytes, "sha256":m.new_sha256, "idempotent":true})
    );
}

#[test]
#[ignore = "explicit isolated trial root and action required; never part of normal tests"]
fn campaign_actor() {
    let root = PathBuf::from(std::env::var_os("UDM_CAMPAIGN_ROOT").expect("trial root required"));
    assert!(root.is_absolute());
    match std::env::var("UDM_CAMPAIGN_ACTION").unwrap().as_str() {
        "setup" => setup(
            &root,
            std::env::var("UDM_CAMPAIGN_MIB")
                .unwrap_or_else(|_| "1".into())
                .parse()
                .unwrap(),
        ),
        "run" => run_trial(
            &root,
            &std::env::var("UDM_CAMPAIGN_CUT").unwrap(),
            &std::env::var("UDM_CAMPAIGN_MODE").unwrap_or_else(|_| "exit".into()),
        ),
        "recover" => recover_trial(&root),
        _ => panic!("unknown campaign action"),
    }
}

#[test]
fn campaign_process_cuts_recover_twice() {
    for cut in CUTS {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("trial");
        setup(&root, 1);
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "finalize::campaign_tests::campaign_actor",
                "--ignored",
                "--nocapture",
            ])
            .env("UDM_CAMPAIGN_ROOT", &root)
            .env("UDM_CAMPAIGN_ACTION", "run")
            .env("UDM_CAMPAIGN_CUT", cut)
            .env("UDM_CAMPAIGN_MODE", "exit")
            // Default-row proof. A driver shell may already hold the knobs.
            .env_remove("UDM_CAMPAIGN_POLICY")
            .env_remove("UDM_CAMPAIGN_HASH");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child.creation_flags(0x08000000);
        }
        let output = child.output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(86),
            "{cut}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains(cut));
        recover_trial(&root);
    }
}
