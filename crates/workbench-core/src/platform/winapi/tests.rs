use super::*;

#[test]
fn timestamp_has_the_backup_format() {
    let ts = local_timestamp();
    assert_eq!(ts.len(), 15);
    assert_eq!(&ts[8..9], "-");
    assert!(ts.chars().filter(|c| *c != '-').all(|c| c.is_ascii_digit()));
}

#[test]
fn reads_the_version_resource_of_a_system_exe() {
    let v = file_version(Path::new(r"C:\Windows\System32\cmd.exe"))
        .unwrap()
        .expect("cmd.exe has a version resource");
    // Without a supportedOS manifest, Windows reports 6.2 as the
    // major.minor of its own files (version lie); the build part is real.
    assert!(matches!((v.0, v.1), (10, 0) | (6, 2)), "{v:?}");
    assert!(v.2 >= 10_000, "{v:?}");
}

#[test]
fn empty_file_has_no_version_resource() {
    let dir = std::env::temp_dir().join(format!("wb-ver-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("php.exe");
    std::fs::write(&exe, b"").unwrap();
    assert_eq!(file_version(&exe).unwrap(), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn mount_point_buffer_layout() {
    let b = mount_point_buffer(Path::new(r"C:\x"));
    // tag
    assert_eq!(&b[0..4], &0xA000_0003u32.to_le_bytes());
    // substitute "\??\C:\x" = 8 chars = 16 bytes; print "C:\x" = 4 chars = 8 bytes
    let data_len = u16::from_le_bytes([b[4], b[5]]);
    assert_eq!(data_len, 8 + 16 + 2 + 8 + 2);
    assert_eq!(b.len(), 8 + data_len as usize);
    assert_eq!(u16::from_le_bytes([b[10], b[11]]), 16); // SubstituteNameLength
    assert_eq!(u16::from_le_bytes([b[12], b[13]]), 18); // PrintNameOffset
    assert_eq!(u16::from_le_bytes([b[14], b[15]]), 8); // PrintNameLength
}

#[test]
fn dpapi_round_trip() {
    let blob = dpapi_protect(b"s3cret", b"Workbench test").unwrap();
    assert!(!blob.windows(6).any(|w| w == b"s3cret"));
    assert_eq!(
        dpapi_unprotect(&blob, b"Workbench test").unwrap(),
        b"s3cret"
    );
    assert!(dpapi_unprotect(&blob, b"other entropy").is_err());
}

#[test]
fn free_space_is_read() {
    assert!(free_bytes(Path::new(r"C:\")).unwrap() > 0);
}

#[test]
fn an_unsigned_program_has_no_signer() {
    // The test binary itself is built here and never signed.
    let me = std::env::current_exe().unwrap();
    assert_eq!(authenticode_signer(&me).unwrap(), None);
    assert!(authenticode_signer(Path::new(r"C:\no\such.exe")).is_err());
}

/// `WB_SIGNED_EXE=<exe> WB_SIGNED_BY=<name> cargo test -p workbench-core
/// signed_program -- --ignored`.
#[test]
#[ignore]
fn signed_program_names_its_signer() {
    let exe = std::env::var("WB_SIGNED_EXE").expect("WB_SIGNED_EXE");
    let by = std::env::var("WB_SIGNED_BY").expect("WB_SIGNED_BY");
    let s = authenticode_signer(Path::new(&exe)).unwrap();
    assert!(s.as_deref().is_some_and(|s| s.contains(&by)), "{s:?}");
}

#[test]
fn reads_the_product_name_without_running_the_file() {
    let cmd = Path::new(r"C:\Windows\System32\cmd.exe");
    let name = version_string(cmd, "ProductName").unwrap().unwrap();
    assert!(name.contains("Windows") && !name.contains('\0'), "{name:?}");
    assert_eq!(version_string(cmd, "NoSuchName").unwrap(), None);
    // This test executable has no version resource.
    let me = std::env::current_exe().unwrap();
    assert_eq!(version_string(&me, "ProductName").unwrap(), None);
    assert!(version_string(Path::new(r"C:\no\such.exe"), "ProductName").is_err());
}
