//! The log tree: where each log goes, by its publisher, and that every log on this computer
//! gets a place of its own.

use evtcore::Session;
use evtcore::channels;

#[test]
fn tree_paths() {
    use channels::Filing::{Classic, Declared, Undeclared};
    let declared = |channel, publisher| channels::tree_path(channel, Declared { publisher, display: publisher, name: channel });
    // Under the publisher that declares the log, split at its first two dashes.
    assert_eq!(
        declared("Microsoft-Windows-Kernel-Power/Thermal-Operational", "Microsoft-Windows-Kernel-Power"),
        ["Microsoft", "Windows", "Kernel-Power", "Thermal-Operational"]
    );
    assert_eq!(
        declared("Microsoft-Windows-Hyper-V-VmSwitch-Operational", "Microsoft-Windows-Hyper-V-VmSwitch"),
        ["Microsoft", "Windows", "Hyper-V-VmSwitch", "Operational"]
    );
    // A log named for something else keeps its name under its publisher.
    assert_eq!(
        declared("Camera_DeviceMFT", "Microsoft-Windows-MF-FrameServer"),
        ["Microsoft", "Windows", "MF-FrameServer", "Camera_DeviceMFT"]
    );
    // A publisher name with fewer than two dashes is one folder.
    assert_eq!(declared("OpenSSH/Operational", "OpenSSH"), ["OpenSSH", "Operational"]);
    assert_eq!(declared("Microsoft-IE/Diagnostic", "Microsoft-IE"), ["Microsoft-IE", "Diagnostic"]);
    // The log's declared (localized) name, and the publisher's.
    assert_eq!(
        channels::tree_path(
            "Els_Hyphenation/Analytic",
            Declared { publisher: "Microsoft-Windows-ELS-Hyphenation", display: "Microsoft-Windows-ELS-Hyphenation", name: "ELS Analytic" }
        ),
        ["Microsoft", "Windows", "ELS-Hyphenation", "ELS Analytic"]
    );
    // Not declared: under its owner by its whole name, or in a folder of its own.
    assert_eq!(
        channels::tree_path("Microsoft-AppV-Client/Debug", Undeclared { owner: "Microsoft-AppV-ServiceLog" }),
        ["Microsoft", "AppV", "ServiceLog", "Microsoft-AppV-Client/Debug"]
    );
    assert_eq!(
        channels::tree_path("NIS-Driver-WFP/Diagnostic", Undeclared { owner: "NisDrvWFP Provider" }),
        ["NIS-Driver-WFP/Diagnostic", "NIS-Driver-WFP/Diagnostic"]
    );
    assert_eq!(channels::tree_path("HardwareEvents", Classic), ["Hardware Events"]);
}

/// Every log on this computer gets a place in the tree, and no two share one.
#[test]
fn every_log_is_filed_once() {
    let session = Session::local();
    let infos: Vec<(String, channels::TreeInfo)> =
        channels::list(&session).unwrap().into_iter().filter_map(|n| channels::tree_info(&session, &n).map(|i| (n, i))).collect();
    let paths = channels::tree_paths(&session, &infos);
    assert_eq!(paths.len(), infos.len());
    let mut seen = std::collections::HashSet::new();
    for ((name, _), p) in infos.iter().zip(&paths) {
        assert!(!p.is_empty() && p.iter().all(|s| !s.is_empty()), "{name}: {p:?}");
        assert!(seen.insert(p.join("\\").to_lowercase()), "{name}: {p:?} is taken");
    }
}
