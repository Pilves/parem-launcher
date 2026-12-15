//! Guard the Android-visible contract of the independent Rust build.
use super::*;

const MANIFEST: &str = include_str!("../../AndroidManifest.xml");
const ACCESSIBILITY: &str = include_str!("../../res/xml/accessibility_service_config.xml");

const EDITIONS: [Edition; 3] = [Edition::Play, Edition::Full, Edition::Isolated];

#[test]
fn drawer_labels_reference_every_setting_and_alias_in_order() {
    let labels = drawer_labels();
    let names = labels
        .split("<item>@string/")
        .skip(1)
        .map(|s| s.split_once("</item>").unwrap().0)
        .collect::<Vec<_>>();
    let mut expected = Vec::new();
    for &(key, aliases) in routes::SETTINGS {
        expected.push(key);
        expected.extend(aliases);
    }
    assert_eq!(names, expected);
    assert!(labels.contains(routes::ARRAY));
    assert!(
        names
            .iter()
            .all(|key| key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
    );
}

#[test]
fn editions_keep_their_own_outputs_and_reject_a_full_isolated_build() -> Result {
    assert_eq!(Edition::select(false, false)?, Edition::Play);
    assert_eq!(Edition::select(true, false)?, Edition::Full);
    assert_eq!(Edition::select(false, true)?, Edition::Isolated);
    assert!(Edition::select(true, true).is_err());
    for (edition, prefix) in [
        (Edition::Play, "parem-rust"),
        (Edition::Full, "parem-rust-full"),
        (Edition::Isolated, "parem-rust-isolated"),
    ] {
        assert_eq!(edition.apk_name(false), format!("{prefix}-debug.apk"));
        assert_eq!(edition.apk_name(true), format!("{prefix}-release.apk"));
    }
    Ok(())
}

#[test]
fn play_rejects_full_permissions_or_receivers_outside_the_markers() {
    for leak in [
        "android.permission.POST_NOTIFICATIONS",
        "com.parem.launcher.helper.GrayscalePairing$Receiver",
        "<!-- full-only -->",
        "<!-- end-full-only -->",
    ] {
        assert!(manifest_for(&format!("{MANIFEST}\n{leak}"), Edition::Play).is_err());
    }
}

#[test]
fn upgrade_builds_let_gradle_supply_the_original_application_identity() -> Result {
    for edition in [Edition::Play, Edition::Full] {
        let manifest = gradle_manifest(include_str!("../../AndroidManifest.xml"), edition)?;
        for standalone in [
            "package=",
            "versionCode",
            "versionName",
            "uses-sdk",
            "rust_app_name",
        ] {
            assert!(!manifest.contains(standalone), "{standalone}");
        }
        assert!(manifest.contains(r#"android:label="@string/app_name""#));
        assert!(manifest.contains("com.parem.launcher.MainActivity"));
        assert!(manifest.contains("android.intent.category.HOME"));
        assert_eq!(
            manifest.contains("GrayscalePairing"),
            edition == Edition::Full
        );
    }
    Ok(())
}

#[test]
fn isolated_has_one_activity_and_no_permissions_or_background_components() {
    let isolated = manifest_for(MANIFEST, Edition::Isolated).unwrap();
    assert!(isolated.contains("com.parem.launcher.MainActivity"));
    assert!(isolated.contains(r#"android:allowBackup="false""#));
    assert!(isolated.contains("android.intent.category.LAUNCHER"));
    for token in [
        "category.HOME",
        "category.DEFAULT",
        "<uses-permission",
        "<service",
        "<receiver",
        "<provider",
        "FakeHomeActivity",
    ] {
        assert!(!isolated.contains(token), "unexpected {token}");
    }
    for leak in [
        "<uses-permission",
        "<uses-permission-sdk-23",
        "<service",
        "<provider",
        "<activity-alias",
        "<intent-filter",
        "<!-- home-only -->",
    ] {
        assert!(manifest_for(&format!("{MANIFEST}\n{leak}"), Edition::Isolated).is_err());
    }
}

fn android_dump(
    part: &str,
    edition: Edition,
    release: bool,
    dump: impl FnOnce(&Build, &Path) -> Result<process::Output>,
) -> Result<String> {
    let sdk = env::var_os("ANDROID_HOME")
        .or_else(|| env::var_os("ANDROID_SDK_ROOT"))
        .ok_or("set ANDROID_HOME to run the Android SDK tests")?;
    let build = Build {
        root: Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_owned(),
        sdk: sdk.into(),
        abis: vec![],
        edition,
        release,
    };
    let stage = build.root.join(format!(
        "tools/target/{part}-test-{}-{edition:?}-{release}",
        process::id()
    ));
    fs::create_dir_all(&stage)?;
    let result = dump(&build, &stage);
    fs::remove_dir_all(&stage)?;
    let output = result?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

#[test]
fn linked_manifests_use_the_test_ids_and_only_the_expected_permissions() -> Result {
    for edition in EDITIONS {
        let isolated = edition == Edition::Isolated;
        let full = edition == Edition::Full;
        for release in [false, true] {
            let xml = android_dump("manifest", edition, release, |build, stage| {
                build.resources(stage)?;
                Ok(build
                    .tool("aapt2")
                    .args(["dump", "xmltree"])
                    .arg(stage.join("unsigned.apk"))
                    .args(["--file", "AndroidManifest.xml"])
                    .output()?)
            })?;
            let package = if isolated {
                "com.parem.launcher.rust.isolated"
            } else {
                "com.parem.launcher.rust"
            };
            assert!(xml.contains(&format!(r#"package="{package}""#)));
            assert_eq!(xml.contains("android:debuggable("), !release);
            assert!(xml.contains("com.parem.launcher.MainActivity"));
            assert!(xml.contains("android.intent.category.LAUNCHER"));
            assert_eq!(xml.contains("android.intent.category.HOME"), !isolated);
            assert_eq!(xml.contains("E: uses-permission"), !isolated);
            assert_eq!(xml.contains("android.permission.POST_NOTIFICATIONS"), full);
            let receiver = adapters::PAIRING.replace('/', ".");
            assert_eq!(xml.contains(&receiver), full);
            if full {
                let (_, rest) = xml.split_once(&receiver).unwrap();
                assert!(
                    rest.lines()
                        .skip(1)
                        .take_while(|line| !line.trim_start().starts_with("E: "))
                        .any(|line| line.contains("android:exported(") && line.ends_with("=false"))
                );
            }
            // Network-constrained JobScheduler requests require network state
            // access for apps targeting Android 14 or newer.
            for permission in [
                "INTERNET",
                "ACCESS_NETWORK_STATE",
                "SET_WALLPAPER",
                "RECEIVE_BOOT_COMPLETED",
            ] {
                let name = format!("android.permission.{permission}");
                assert_eq!(xml.contains(&name), !isolated, "{permission}");
            }
        }
    }
    Ok(())
}

#[test]
fn full_resources_overlay_the_matching_shared_locales_only_in_full() -> Result {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for edition in EDITIONS {
        let full = edition == Edition::Full;
        let resources = android_dump("resources", edition, false, |build, stage| {
            build.resources(stage)?;
            Ok(build
                .tool("aapt2")
                .args(["dump", "resources"])
                .arg(stage.join("unsigned.apk"))
                .output()?)
        })?;
        for key in [
            "grayscale_pair_",
            "grayscale_grant_wifi",
            "lock_consent_restricted",
        ] {
            assert_eq!(resources.contains(&format!("string/{key}")), full, "{key}");
        }
        for locale in ["values", "values-de", "values-et"] {
            for layer in ["shared-res", "res-full"] {
                let text =
                    fs::read_to_string(source.join(format!("{layer}/{locale}/strings.xml")))?;
                let (_, after) = text
                    .split_once(r#"<string name="onboarding_row_grayscale_caption">"#)
                    .unwrap();
                let (caption, _) = after.split_once("</string>").unwrap();
                assert_eq!(
                    resources.contains(caption),
                    (layer == "res-full") == full,
                    "{edition:?} {locale} {layer}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn launcher_window_keeps_cutouts_clear_and_uses_the_original_fade() {
    assert!(MANIFEST.contains(r#"android:theme="@style/LauncherTheme""#));
    let styles = include_str!("../../res/values/styles.xml");
    let (theme, animation) = styles
        .split_once(r#"<style name="WindowAnimationTransition">"#)
        .unwrap();
    for (attr, value) in [
        ("windowLayoutInDisplayCutoutMode", "shortEdges"),
        ("enforceNavigationBarContrast", "false"),
        ("colorEdgeEffect", "@android:color/transparent"),
        ("windowAnimationStyle", "@style/WindowAnimationTransition"),
    ] {
        assert!(
            theme.contains(&format!(r#"name="android:{attr}">{value}</item>"#)),
            "{attr}"
        );
    }
    assert!(
        animation.contains(r#"name="android:windowEnterAnimation">@android:anim/fade_in</item>"#)
    );
    assert!(
        animation.contains(r#"name="android:windowExitAnimation">@android:anim/fade_out</item>"#)
    );
}

#[test]
fn system_component_names_and_accessibility_scope_match_the_launcher() {
    for class in [
        adapters::APP,
        adapters::BACKUP,
        adapters::ACTIVITY,
        adapters::FAKE_HOME,
        adapters::ADMIN,
        adapters::LOCK,
        adapters::QUIET,
        adapters::JOBS,
        adapters::PAIRING,
    ] {
        assert!(MANIFEST.contains(&class.replace('/', ".")), "{class}");
    }
    let (_, quiet) = MANIFEST
        .split_once("com.parem.launcher.helper.notifications.QuietNotificationListener")
        .unwrap();
    let (quiet, _) = quiet.split_once('>').unwrap();
    assert!(quiet.contains(r#"android:enabled="false""#));
    assert!(quiet.contains("android.permission.BIND_NOTIFICATION_LISTENER_SERVICE"));
    assert!(ACCESSIBILITY.contains(r#"android:packageNames="com.parem.launcher.rust""#));
    let upgrade = include_str!("../../gradle/accessibility_service_config.xml");
    let (_, upgrade) = upgrade.split_once("<accessibility-service").unwrap();
    assert!(
        upgrade.contains(r#"android:packageNames="com.parem.launcher.debug,com.parem.launcher""#)
    );
    for config in [ACCESSIBILITY, upgrade] {
        assert!(config.contains(r#"android:accessibilityEventTypes="typeViewClicked""#));
        assert!(config.contains(r#"android:accessibilityFlags="flagDefault""#));
        assert!(!config.contains("canRetrieveWindowContent"));
    }
}

// D8 checks the hand-emitted class files while lowering them to DEX. Check
// the actual result, including the mutable fields used by the Rust side.
#[test]
fn android_accepts_the_callback_set_for_each_edition() -> Result {
    for edition in EDITIONS {
        let isolated = edition == Edition::Isolated;
        let full = edition == Edition::Full;
        let dump = android_dump("dex", edition, false, |build, stage| {
            build.dex(stage)?;
            Ok(build
                .tool("dexdump")
                .arg("-d")
                .arg(stage.join("classes.dex"))
                .output()?)
        })?;
        let required = exports::declarations(&dump)?;
        assert_eq!(required.len(), dump.matches("NATIVE)").count());
        assert!(required.contains("Java_com_parem_launcher_MainActivity_create"));
        assert!(required.contains("Java_com_parem_launcher_MainActivity_windowFocus"));
        assert!(required.contains("Java_com_parem_launcher_rust_LockTarget_initInfo"));
        assert!(required.contains("Java_com_parem_launcher_rust_SwitchRow_initInfo"));
        assert!(required.contains("Java_com_parem_launcher_rust_WidgetHost_providers"));
        let (_, host) = dump
            .split_once(&format!("'L{};'", adapters::WIDGET_HOST))
            .unwrap();
        let host = host.split("Class descriptor").next().unwrap();
        assert!(host.contains("'onCreateView'"));
        assert!(host.contains("'(Landroid/content/Context;ILandroid/appwidget/AppWidgetProviderInfo;)Landroid/appwidget/AppWidgetHostView;'"));
        assert!(
            host.lines()
                .any(|line| line.contains("new-instance") && line.contains(adapters::WIDGET_VIEW))
        );
        let (_, view) = dump
            .split_once(&format!("'L{};'", adapters::WIDGET_VIEW))
            .unwrap();
        let view = view.split("Class descriptor").next().unwrap();
        assert!(view.contains("'Landroid/appwidget/AppWidgetHostView;'"));
        assert!(view.contains("'getErrorView'"));
        assert!(view.contains("'()Landroid/view/View;'"));
        assert!(
            view.lines()
                .any(|line| line.contains("iput-boolean") && line.contains("showedError"))
        );
        assert!(
            view.lines()
                .any(|line| line.contains("invoke-super") && line.contains("getErrorView"))
        );
        let (_, field) = view.split_once("'showedError'").unwrap();
        let mut lines = field.lines().skip(1);
        assert!(lines.next().unwrap().ends_with("'Z'"));
        assert!(lines.next().unwrap().ends_with("(PUBLIC)"));
        assert!(required.contains("Java_com_parem_launcher_rust_AppChanges_onShortcutsChanged"));
        assert_eq!(required.contains(exports::PAIRING), full);
        assert_eq!(dump.contains(adapters::PAIRING), full);
        assert!(required.contains("Java_com_parem_launcher_rust_GrayscaleWatch_onReceive"));
        assert!(required.contains("Java_com_parem_launcher_rust_GrayscaleWatch_run"));
        assert!(required.contains("Java_com_parem_launcher_rust_ClockUpdates_onReceive"));
        assert_eq!(
            required.contains("Java_com_parem_launcher_rust_ProfileChanges_onReceive"),
            !isolated
        );
        assert!(required.contains("Java_com_parem_launcher_rust_ClockFormat_onChange"));
        assert_eq!(dump.contains(adapters::LOCAL_SERVICES), full);
        assert_eq!(dump.contains("'onServiceResolved'"), full);
        if full {
            let (_, receiver) = dump.split_once(adapters::PAIRING).unwrap();
            let class = receiver.split("Class descriptor").next().unwrap();
            assert!(class.contains("'Landroid/content/BroadcastReceiver;'"));
            let (_, receive) = class.split_once("'onReceive'").unwrap();
            let mut lines = receive.lines().skip(1);
            assert!(
                lines
                    .next()
                    .unwrap()
                    .ends_with("'(Landroid/content/Context;Landroid/content/Intent;)V'")
            );
            assert!(lines.next().unwrap().ends_with("(PUBLIC NATIVE)"));
        }
        assert_eq!(
            required.contains("Java_com_parem_launcher_rust_Jobs_onStartJob"),
            !isolated
        );
        for name in [
            adapters::APP,
            adapters::ACTIVITY,
            adapters::BACKUP,
            adapters::CHANGES,
            adapters::LISTENER,
            adapters::KEYBOARD,
            adapters::ADAPTER,
            adapters::TORCH,
            adapters::HOME_ACTIONS,
            adapters::LOCK_TARGET,
        ] {
            assert!(dump.contains(&format!("'L{name};'")), "{name}");
        }
        for name in [
            adapters::LOCK,
            adapters::ADMIN,
            adapters::QUIET,
            adapters::JOBS,
            adapters::FAKE_HOME,
        ] {
            assert_eq!(dump.contains(&format!("'L{name};'")), !isolated, "{name}");
        }
        for field in ["nativeHandle", "count"] {
            let (_, rest) = dump.split_once(&format!("'{field}'")).unwrap();
            let mut lines = rest.lines().skip(1);
            assert!(lines.next().unwrap().ends_with("'I'"));
            assert!(lines.next().unwrap().ends_with("(PUBLIC)"));
        }
        assert!(required.contains("Java_com_parem_launcher_rust_Keyboard_onReady"));
        assert!(required.contains("Java_com_parem_launcher_rust_Keyboard_doFrame"));
        let (_, keyboard) = dump
            .split_once("'Lcom/parem/launcher/rust/Keyboard;'")
            .unwrap();
        let keyboard = keyboard.split("Class descriptor").next().unwrap();
        for kind in [
            "Ljava/lang/ref/WeakReference;",
            "Landroid/view/WindowInsetsAnimationControlListener;",
            "Landroid/view/Choreographer$FrameCallback;",
        ] {
            assert!(keyboard.contains(kind), "{kind}");
        }
        for (name, ty) in [
            (
                "imeController",
                "Landroid/view/WindowInsetsAnimationController;",
            ),
            ("imeNext", "Landroid/os/Message;"),
            ("imeShown", "Z"),
            ("imeDuration", "J"),
            ("imeStart", "J"),
            (
                "onReady",
                "(Landroid/view/WindowInsetsAnimationController;I)V",
            ),
            (
                "onCancelled",
                "(Landroid/view/WindowInsetsAnimationController;)V",
            ),
            (
                "onFinished",
                "(Landroid/view/WindowInsetsAnimationController;)V",
            ),
            ("doFrame", "(J)V"),
        ] {
            let (_, entry) = keyboard.split_once(&format!("'{name}'")).unwrap();
            assert!(
                entry.lines().nth(1).unwrap().ends_with(&format!("'{ty}'")),
                "{name}"
            );
        }
        for callback in ["onCancelled", "onFinished"] {
            let (_, body) = keyboard.split_once(&format!("'{callback}'")).unwrap();
            let body = body.split("\n    #").next().unwrap();
            assert!(body.contains(".imeController:"), "{callback}");
            assert!(body.contains(".clear:()V"), "{callback}");
            assert!(body.contains(".sendToTarget:()V"), "{callback}");
        }
        assert_eq!(dump.matches("'onClick'").count(), 1);
        assert!(dump.contains("'(Landroid/app/Activity;II)V'"));
        assert!(
            dump.contains("'(ILandroid/view/View;Landroid/view/ViewGroup;)Landroid/view/View;'")
        );
        assert!(dump.contains(
            "'(Landroid/view/View;Landroid/view/WindowInsets;)Landroid/view/WindowInsets;'"
        ));
    }
    Ok(())
}
