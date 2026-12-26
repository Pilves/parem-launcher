//! Emit just the JVM class-file structures Android needs for its callbacks.
//! Bodies are constructors, field accessors, super and JNI calls. D8 converts
//! these files to DEX. No source compiler or application logic lives here.

pub const ACTIVITY: &str = "com/parem/launcher/MainActivity";
pub const APP: &str = "com/parem/launcher/ParemApp";
pub const BACKUP: &str = "com/parem/launcher/ParemBackupAgent";
pub const FAKE_HOME: &str = "com/parem/launcher/helper/FakeHomeActivity";
pub const WIDGET_HOST: &str = "com/parem/launcher/rust/WidgetHost";
pub const WIDGET_VIEW: &str = "com/parem/launcher/rust/WidgetView";
pub const CHANGES: &str = "com/parem/launcher/rust/AppChanges";
pub const PROFILES: &str = "com/parem/launcher/rust/ProfileChanges";
pub const HOME_ACTIONS: &str = "com/parem/launcher/rust/HomeActions";
pub const CLOCK_FORMAT: &str = "com/parem/launcher/rust/ClockFormat";
pub const CLOCK: &str = "com/parem/launcher/rust/ClockUpdates";
pub const TORCH: &str = "com/parem/launcher/rust/Torch";
pub const SWITCH_ROW: &str = "com/parem/launcher/rust/SwitchRow";
pub const LOCK_TARGET: &str = "com/parem/launcher/rust/LockTarget";
pub const LOCK: &str = "com/parem/launcher/helper/MyAccessibilityService";
pub const ADMIN: &str = "com/parem/launcher/listener/DeviceAdmin";
pub const WATCH: &str = "com/parem/launcher/rust/GrayscaleWatch";
pub const LOCAL_SERVICES: &str = "com/parem/launcher/rust/LocalServices";
pub const PAIRING: &str = "com/parem/launcher/helper/GrayscalePairing$Receiver";
pub const QUIET: &str = "com/parem/launcher/helper/notifications/QuietNotificationListener";
pub const JOBS: &str = "com/parem/launcher/rust/Jobs";
pub const ADAPTER: &str = "com/parem/launcher/rust/Adapter";
pub const LISTENER: &str = "com/parem/launcher/rust/Listener";
pub const KEYBOARD: &str = "com/parem/launcher/rust/Keyboard";

const PUBLIC: u16 = 0x0001;
const PRIVATE: u16 = 0x0002;
const STATIC: u16 = 0x0008;
const FINAL: u16 = 0x0010;
const SUPER: u16 = 0x0020;
const NATIVE: u16 = 0x0100;

// Each argument used by the adapters takes one local slot and one stack slot.
const THIS: u8 = 0x2a; // aload_0
const OBJECT_1: u8 = 0x2b;
const OBJECT_2: u8 = 0x2c;
const OBJECT_3: u8 = 0x2d;
const INT_1: u8 = 0x1b;
const INT_2: u8 = 0x1c;
const INT_3: u8 = 0x1d;
const ACONST_NULL: u8 = 0x01;
const ICONST_1: u8 = 0x04;
const DUP: u8 = 0x59;
const NEW: u8 = 0xbb;
const IFEQ: u8 = 0x99;
const IFNULL: u8 = 0xc6;
const GETFIELD: u8 = 0xb4;
const I2L: u8 = 0x85;
const IRETURN: u8 = 0xac;
const LRETURN: u8 = 0xad;
const ARETURN: u8 = 0xb0;
const RETURN: u8 = 0xb1;
const INVOKEVIRTUAL: u8 = 0xb6;
const INVOKESPECIAL: u8 = 0xb7;
const INVOKESTATIC: u8 = 0xb8;
const PUTFIELD: u8 = 0xb5;
const LDC_W: u8 = 0x13;

fn instruction(opcode: u8, index: u16) -> [u8; 3] {
    let [high, low] = index.to_be_bytes();
    [opcode, high, low]
}

fn words(numbers: &[u16]) -> Vec<u8> {
    numbers.iter().flat_map(|x| x.to_be_bytes()).collect()
}

#[derive(Default)]
struct Class {
    constants: Vec<Vec<u8>>,
    name: u16,
    parent: u16,
    interfaces: Vec<u16>,
    fields: Vec<Vec<u8>>,
    methods: Vec<Vec<u8>>,
}

impl Class {
    fn new(name: &str, parent: &str) -> Self {
        let mut class = Self::default();
        class.name = class.class_ref(name);
        class.parent = class.class_ref(parent);
        class
    }

    // JVM constant pool indexes start at one. Only the single-slot tags
    // Utf8, Class, String, Fieldref, Methodref and NameAndType are needed.
    fn constant(&mut self, tag: u8, payload: &[u8]) -> u16 {
        let mut entry = vec![tag];
        entry.extend(payload);
        if let Some(i) = self.constants.iter().position(|v| v == &entry) {
            return (i + 1) as u16;
        }
        self.constants.push(entry);
        self.constants.len().try_into().unwrap()
    }

    fn text(&mut self, s: &str) -> u16 {
        // All adapter names and descriptors are in the ASCII subset of MUTF-8.
        assert!(s.is_ascii() && !s.contains('\0'));
        let mut data = words(&[s.len().try_into().unwrap()]);
        data.extend(s.as_bytes());
        self.constant(1, &data)
    }

    fn class_ref(&mut self, name: &str) -> u16 {
        let text = self.text(name);
        self.constant(7, &words(&[text]))
    }

    fn member_ref(&mut self, tag: u8, owner: u16, name: &str, descriptor: &str) -> u16 {
        let signature = words(&[self.text(name), self.text(descriptor)]);
        let pair = self.constant(12, &signature);
        self.constant(tag, &words(&[owner, pair]))
    }

    fn field(&mut self, access: u16, name: &str, descriptor: &str) -> u16 {
        let field = words(&[access, self.text(name), self.text(descriptor), 0]);
        self.fields.push(field);
        self.member_ref(9, self.name, name, descriptor)
    }

    fn native(&mut self, access: u16, name: &str, descriptor: &str) {
        let method = words(&[access | NATIVE, self.text(name), self.text(descriptor), 0]);
        self.methods.push(method);
    }

    fn code(&mut self, access: u16, name: &str, desc: &str, stack: u16, locals: u16, body: &[u8]) {
        let mut method = words(&[
            access,
            self.text(name),
            self.text(desc),
            1,
            self.text("Code"),
        ]);
        let length = body.len() as u32;
        method.extend((length + 12).to_be_bytes());
        method.extend(words(&[stack, locals]));
        method.extend(length.to_be_bytes());
        method.extend(body);
        method.extend(words(&[0, 0])); // no exception handlers or nested attributes
        self.methods.push(method);
    }

    fn super_init(&mut self) -> Vec<u8> {
        let init = self.member_ref(10, self.parent, "<init>", "()V");
        let mut body = vec![THIS];
        body.extend(instruction(INVOKESPECIAL, init));
        body
    }

    fn forward(&mut self, callback: &str, native: &str, desc: &str, loads: &[u8], order: Order) {
        self.native(PRIVATE, native, desc);
        let parent = self.member_ref(10, self.parent, callback, desc);
        let local = self.member_ref(10, self.name, native, desc);
        let mut body = Vec::new();
        let calls = match order {
            Order::AfterSuper => [parent, local],
            Order::BeforeSuper => [local, parent],
        };
        for method in calls {
            body.push(THIS);
            body.extend(loads);
            body.extend(instruction(INVOKESPECIAL, method));
        }
        body.push(RETURN);
        let slots = 1 + loads.len() as u16;
        self.code(PUBLIC, callback, desc, slots, slots, &body);
    }

    fn finish(self) -> Vec<u8> {
        // Version 49 lets D8 infer stack types at the key callback branch.
        let mut bytes = words(&[0xcafe, 0xbabe, 0, 49, self.constants.len() as u16 + 1]);
        bytes.extend(self.constants.into_iter().flatten());
        bytes.extend(words(&[
            PUBLIC | FINAL | SUPER,
            self.name,
            self.parent,
            self.interfaces.len() as u16,
        ]));
        bytes.extend(words(&self.interfaces));
        for members in [self.fields, self.methods] {
            bytes.extend(words(&[members.len() as u16]));
            bytes.extend(members.into_iter().flatten());
        }
        bytes.extend(words(&[0])); // class attributes
        bytes
    }
}

enum Order {
    BeforeSuper,
    AfterSuper,
}

// Android may start a service or receiver before the first activity exists.
// Each framework entry point must be able to load the Rust library itself.
fn component(name: &str, parent: &str) -> Class {
    let mut class = Class::new(name, parent);
    let mut constructor = class.super_init();
    constructor.push(RETURN);
    class.code(PUBLIC, "<init>", "()V", 1, 1, &constructor);

    let system = class.class_ref("java/lang/System");
    let load = class.member_ref(10, system, "loadLibrary", "(Ljava/lang/String;)V");
    let name = class.text("parem_launcher");
    let library = class.constant(8, &words(&[name]));
    let mut init = instruction(LDC_W, library).to_vec();
    init.extend(instruction(INVOKESTATIC, load));
    init.push(RETURN);
    class.code(STATIC, "<clinit>", "()V", 1, 0, &init);
    class
}

pub fn activity() -> Vec<u8> {
    use Order::*;
    let mut class = component(ACTIVITY, "android/app/Activity");
    class.field(PUBLIC, "nativeHandle", "I");
    class.forward(
        "onCreate",
        "create",
        "(Landroid/os/Bundle;)V",
        &[OBJECT_1],
        AfterSuper,
    );
    class.forward(
        "onSaveInstanceState",
        "save",
        "(Landroid/os/Bundle;)V",
        &[OBJECT_1],
        BeforeSuper,
    );
    class.forward(
        "onConfigurationChanged",
        "configurationChanged",
        "(Landroid/content/res/Configuration;)V",
        &[OBJECT_1],
        AfterSuper,
    );
    class.forward("onStart", "start", "()V", &[], AfterSuper);
    class.forward("onResume", "resume", "()V", &[], AfterSuper);
    class.forward(
        "onWindowFocusChanged",
        "windowFocus",
        "(Z)V",
        &[INT_1],
        AfterSuper,
    );
    class.forward("onPause", "pause", "()V", &[], BeforeSuper);
    class.forward("onStop", "stop", "()V", &[], BeforeSuper);
    class.forward("onDestroy", "destroy", "()V", &[], BeforeSuper);
    class.forward(
        "onNewIntent",
        "newIntent",
        "(Landroid/content/Intent;)V",
        &[OBJECT_1],
        AfterSuper,
    );
    class.forward(
        "onActivityResult",
        "activityResult",
        "(IILandroid/content/Intent;)V",
        &[INT_1, INT_2, OBJECT_3],
        AfterSuper,
    );
    class.forward(
        "onRequestPermissionsResult",
        "permissionResult",
        "(I[Ljava/lang/String;[I)V",
        &[INT_1, OBJECT_2, OBJECT_3],
        AfterSuper,
    );
    class.native(PUBLIC, "onBackPressed", "()V");

    // If Rust consumes this key, return true. Otherwise pass it through
    // to Activity.onKeyDown with the original code and event.
    let key = "(ILandroid/view/KeyEvent;)Z";
    class.native(PRIVATE, "keyDown", key);
    let native = class.member_ref(10, class.name, "keyDown", key);
    let parent = class.member_ref(10, class.parent, "onKeyDown", key);
    let args = [THIS, INT_1, OBJECT_2];
    let mut body = args.to_vec();
    body.extend(instruction(INVOKESPECIAL, native));
    body.extend(instruction(IFEQ, 5)); // skip this branch and the two return instructions
    body.extend([ICONST_1, IRETURN]);
    body.extend(args);
    body.extend(instruction(INVOKESPECIAL, parent));
    body.push(IRETURN);
    class.code(PUBLIC, "onKeyDown", key, 3, 3, &body);
    class.finish()
}

// Keep this API 30 interface off Listener, which also loads on Android 10.
pub fn keyboard() -> Vec<u8> {
    // A slow IME must not keep a detached drawer and its activity alive.
    let mut class = Class::new(KEYBOARD, "java/lang/ref/WeakReference");
    for interface in [
        "android/view/WindowInsetsAnimationControlListener",
        "android/view/Choreographer$FrameCallback",
    ] {
        let listener = class.class_ref(interface);
        class.interfaces.push(listener);
    }
    let next = class.field(PRIVATE, "imeNext", "Landroid/os/Message;");
    class.field(PRIVATE, "imeShown", "Z");
    class.field(PRIVATE, "imeDuration", "J");
    class.field(PRIVATE, "imeStart", "J");
    let controller = class.field(
        PRIVATE,
        "imeController",
        "Landroid/view/WindowInsetsAnimationController;",
    );
    let init = class.member_ref(10, class.parent, "<init>", "(Ljava/lang/Object;)V");
    let mut body = vec![THIS, OBJECT_1];
    body.extend(instruction(INVOKESPECIAL, init));
    body.push(RETURN);
    class.code(PUBLIC, "<init>", "(Landroid/view/View;)V", 2, 2, &body);
    class.native(
        PUBLIC,
        "onReady",
        "(Landroid/view/WindowInsetsAnimationController;I)V",
    );
    class.native(PUBLIC, "doFrame", "(J)V");
    let mut clear = vec![THIS, ACONST_NULL];
    clear.extend(instruction(PUTFIELD, controller));
    // Drop the editor on either terminal callback, even before GC runs.
    let release = class.member_ref(10, class.parent, "clear", "()V");
    clear.push(THIS);
    clear.extend(instruction(INVOKEVIRTUAL, release));
    // Only a second swipe can register a message. Never replay it.
    let message = class.class_ref("android/os/Message");
    let send = class.member_ref(10, message, "sendToTarget", "()V");
    clear.push(THIS);
    clear.extend(instruction(GETFIELD, next));
    clear.extend(instruction(IFNULL, 15)); // 3 + 7 to send + 5 to clear
    clear.push(THIS);
    clear.extend(instruction(GETFIELD, next));
    clear.extend(instruction(INVOKEVIRTUAL, send));
    clear.extend([THIS, ACONST_NULL]);
    clear.extend(instruction(PUTFIELD, next));
    clear.push(RETURN);
    for method in ["onCancelled", "onFinished"] {
        class.code(
            PUBLIC,
            method,
            "(Landroid/view/WindowInsetsAnimationController;)V",
            2,
            2,
            &clear,
        );
    }
    class.finish()
}

pub fn listener() -> Vec<u8> {
    let mut class = Class::new(LISTENER, "java/lang/Object");
    owner_constructor(&mut class, None);

    for (interface, method, descriptor) in [
        (
            "android/view/View$OnClickListener",
            "onClick",
            "(Landroid/view/View;)V",
        ),
        (
            "android/view/View$OnLongClickListener",
            "onLongClick",
            "(Landroid/view/View;)Z",
        ),
        (
            "android/view/View$OnTouchListener",
            "onTouch",
            "(Landroid/view/View;Landroid/view/MotionEvent;)Z",
        ),
        (
            "android/view/View$OnDragListener",
            "onDrag",
            "(Landroid/view/View;Landroid/view/DragEvent;)Z",
        ),
        (
            "android/view/View$OnApplyWindowInsetsListener",
            "onApplyWindowInsets",
            "(Landroid/view/View;Landroid/view/WindowInsets;)Landroid/view/WindowInsets;",
        ),
        (
            "android/text/TextWatcher",
            "afterTextChanged",
            "(Landroid/text/Editable;)V",
        ),
        (
            "android/widget/TextView$OnEditorActionListener",
            "onEditorAction",
            "(Landroid/widget/TextView;ILandroid/view/KeyEvent;)Z",
        ),
        (
            "android/widget/AdapterView$OnItemClickListener",
            "onItemClick",
            "(Landroid/widget/AdapterView;Landroid/view/View;IJ)V",
        ),
        (
            "android/widget/AdapterView$OnItemLongClickListener",
            "onItemLongClick",
            "(Landroid/widget/AdapterView;Landroid/view/View;IJ)Z",
        ),
        ("java/lang/Runnable", "run", "()V"),
        (
            "android/content/DialogInterface$OnDismissListener",
            "onDismiss",
            "(Landroid/content/DialogInterface;)V",
        ),
        (
            "android/app/WallpaperManager$OnColorsChangedListener",
            "onColorsChanged",
            "(Landroid/app/WallpaperColors;I)V",
        ),
    ] {
        let index = class.class_ref(interface);
        class.interfaces.push(index);
        class.native(PUBLIC, method, descriptor);
    }
    // Layout and click listeners each have their own binding token. The
    // Rust layout observer needs the current view, not the old bounds.
    let layout = class.class_ref("android/view/View$OnLayoutChangeListener");
    class.interfaces.push(layout);
    let action = class.member_ref(10, class.name, "onClick", "(Landroid/view/View;)V");
    let mut body = vec![THIS, OBJECT_1];
    body.extend(instruction(INVOKEVIRTUAL, action));
    body.push(RETURN);
    class.code(
        PUBLIC,
        "onLayoutChange",
        "(Landroid/view/View;IIIIIIII)V",
        2,
        10,
        &body,
    );

    for method in ["beforeTextChanged", "onTextChanged"] {
        class.code(
            PUBLIC,
            method,
            "(Ljava/lang/CharSequence;III)V",
            0,
            5,
            &[RETURN],
        );
    }
    class.finish()
}

fn owner_constructor(class: &mut Class, count: Option<u16>) {
    let owner = class.field(PUBLIC | FINAL, "owner", "Landroid/app/Activity;");
    let token = class.field(PUBLIC | FINAL, "token", "I");
    let mut body = class.super_init();
    body.extend([THIS, OBJECT_1]);
    body.extend(instruction(PUTFIELD, owner));
    body.extend([THIS, INT_2]);
    body.extend(instruction(PUTFIELD, token));
    let (desc, locals) = if let Some(count) = count {
        body.extend([THIS, INT_3]);
        body.extend(instruction(PUTFIELD, count));
        ("(Landroid/app/Activity;II)V", 4)
    } else {
        ("(Landroid/app/Activity;I)V", 3)
    };
    body.push(RETURN);
    class.code(PUBLIC, "<init>", desc, 2, locals, &body);
}

pub fn adapter() -> Vec<u8> {
    let mut class = Class::new(ADAPTER, "android/widget/BaseAdapter");
    let count = class.field(PUBLIC, "count", "I");
    owner_constructor(&mut class, Some(count));

    // The Rust side owns rows. Android only needs the current size and
    // position to recycle views and dispatch item taps.
    let mut size = vec![THIS];
    size.extend(instruction(GETFIELD, count));
    size.push(IRETURN);
    class.code(PUBLIC, "getCount", "()I", 1, 1, &size);
    class.code(
        PUBLIC,
        "getItem",
        "(I)Ljava/lang/Object;",
        1,
        2,
        &[ACONST_NULL, ARETURN],
    );
    class.code(PUBLIC, "getItemId", "(I)J", 2, 2, &[INT_1, I2L, LRETURN]);
    class.native(
        PUBLIC,
        "getView",
        "(ILandroid/view/View;Landroid/view/ViewGroup;)Landroid/view/View;",
    );
    class.finish()
}

pub fn accessibility_delegate(name: &str) -> Vec<u8> {
    let mut class = Class::new(name, "android/view/View$AccessibilityDelegate");
    let mut constructor = class.super_init();
    constructor.push(RETURN);
    class.code(PUBLIC, "<init>", "()V", 1, 1, &constructor);
    class.forward(
        "onInitializeAccessibilityNodeInfo",
        "initInfo",
        "(Landroid/view/View;Landroid/view/accessibility/AccessibilityNodeInfo;)V",
        &[OBJECT_1, OBJECT_2],
        Order::AfterSuper,
    );
    class.finish()
}

pub fn lock() -> Vec<u8> {
    let mut class = component(LOCK, "android/accessibilityservice/AccessibilityService");
    class.native(PUBLIC, "onServiceConnected", "()V");
    class.native(
        PUBLIC,
        "onAccessibilityEvent",
        "(Landroid/view/accessibility/AccessibilityEvent;)V",
    );
    class.code(PUBLIC, "onInterrupt", "()V", 0, 1, &[RETURN]);
    class.finish()
}

pub fn admin() -> Vec<u8> {
    let mut class = component(ADMIN, "android/app/admin/DeviceAdminReceiver");
    for method in ["onEnabled", "onDisabled"] {
        class.native(
            PUBLIC,
            method,
            "(Landroid/content/Context;Landroid/content/Intent;)V",
        );
    }
    class.finish()
}

pub fn watch() -> Vec<u8> {
    let mut class = component(WATCH, "android/content/BroadcastReceiver");
    let runnable = class.class_ref("java/lang/Runnable");
    class.interfaces.push(runnable);
    class.native(
        PUBLIC,
        "onReceive",
        "(Landroid/content/Context;Landroid/content/Intent;)V",
    );
    class.native(PUBLIC, "run", "()V");
    class.finish()
}

// Android delivers DNS-SD callbacks on a framework thread. Forward the
// object to a bounded queue. Resolve and discovery each own a fresh queue,
// so late callbacks from one request can never satisfy a different one.
pub fn local_services() -> Vec<u8> {
    let mut class = Class::new(LOCAL_SERVICES, "java/lang/Object");
    for name in [
        "android/net/nsd/NsdManager$DiscoveryListener",
        "android/net/nsd/NsdManager$ResolveListener",
    ] {
        let interface = class.class_ref(name);
        class.interfaces.push(interface);
    }
    let queue = class.field(
        PRIVATE | FINAL,
        "queue",
        "Ljava/util/concurrent/LinkedBlockingQueue;",
    );
    let mut init = class.super_init();
    init.extend([THIS, OBJECT_1]);
    init.extend(instruction(PUTFIELD, queue));
    init.push(RETURN);
    class.code(
        PUBLIC,
        "<init>",
        "(Ljava/util/concurrent/LinkedBlockingQueue;)V",
        2,
        2,
        &init,
    );

    let owner = class.class_ref("java/util/concurrent/LinkedBlockingQueue");
    let offer = class.member_ref(10, owner, "offer", "(Ljava/lang/Object;)Z");
    const POP: u8 = 0x57;
    // The listener itself is the end-of-request sentinel on failure.
    for (name, signature, value, slots) in [
        (
            "onServiceFound",
            "(Landroid/net/nsd/NsdServiceInfo;)V",
            OBJECT_1,
            2,
        ),
        (
            "onServiceResolved",
            "(Landroid/net/nsd/NsdServiceInfo;)V",
            OBJECT_1,
            2,
        ),
        (
            "onResolveFailed",
            "(Landroid/net/nsd/NsdServiceInfo;I)V",
            THIS,
            3,
        ),
        ("onStartDiscoveryFailed", "(Ljava/lang/String;I)V", THIS, 3),
    ] {
        let mut body = vec![THIS];
        body.extend(instruction(GETFIELD, queue));
        body.push(value);
        body.extend(instruction(INVOKEVIRTUAL, offer));
        body.extend([POP, RETURN]);
        class.code(PUBLIC, name, signature, 2, slots, &body);
    }
    for (name, signature, slots) in [
        ("onServiceLost", "(Landroid/net/nsd/NsdServiceInfo;)V", 2),
        ("onDiscoveryStarted", "(Ljava/lang/String;)V", 2),
        ("onDiscoveryStopped", "(Ljava/lang/String;)V", 2),
        ("onStopDiscoveryFailed", "(Ljava/lang/String;I)V", 3),
    ] {
        class.code(PUBLIC, name, signature, 0, slots, &[RETURN]);
    }
    class.finish()
}

pub fn pairing() -> Vec<u8> {
    let mut class = component(PAIRING, "android/content/BroadcastReceiver");
    class.native(
        PUBLIC,
        "onReceive",
        "(Landroid/content/Context;Landroid/content/Intent;)V",
    );
    class.finish()
}

pub fn quiet() -> Vec<u8> {
    let mut class = component(
        QUIET,
        "android/service/notification/NotificationListenerService",
    );
    class.native(PUBLIC, "onListenerConnected", "()V");
    class.native(PUBLIC, "onListenerDisconnected", "()V");
    class.native(PUBLIC, "onNotificationPosted", "(Landroid/service/notification/StatusBarNotification;Landroid/service/notification/NotificationListenerService$RankingMap;)V");
    class.forward("onDestroy", "destroy", "()V", &[], Order::BeforeSuper);
    class.finish()
}

pub fn jobs() -> Vec<u8> {
    let mut class = component(JOBS, "android/app/job/JobService");
    for method in ["onStartJob", "onStopJob"] {
        class.native(PUBLIC, method, "(Landroid/app/job/JobParameters;)Z");
    }
    class.finish()
}

pub fn app() -> Vec<u8> {
    let mut class = component(APP, "android/app/Application");
    class.forward("onCreate", "create", "()V", &[], Order::AfterSuper);
    class.finish()
}

pub fn backup() -> Vec<u8> {
    let mut class = component(BACKUP, "android/app/backup/BackupAgent");
    // Full backup is performed by Android. Only the restore hook is needed.
    class.code(PUBLIC, "onBackup", "(Landroid/os/ParcelFileDescriptor;Landroid/app/backup/BackupDataOutput;Landroid/os/ParcelFileDescriptor;)V", 0, 4, &[RETURN]);
    class.code(
        PUBLIC,
        "onRestore",
        "(Landroid/app/backup/BackupDataInput;ILandroid/os/ParcelFileDescriptor;)V",
        0,
        4,
        &[RETURN],
    );
    class.native(PUBLIC, "onRestoreFinished", "()V");
    class.finish()
}

pub fn fake_home() -> Vec<u8> {
    let mut class = component(FAKE_HOME, "android/app/Activity");
    let desc = "(Landroid/os/Bundle;)V";
    let create = class.member_ref(10, class.parent, "onCreate", desc);
    let finish = class.member_ref(10, class.parent, "finish", "()V");
    let mut body = vec![THIS, OBJECT_1];
    body.extend(instruction(INVOKESPECIAL, create));
    body.push(THIS);
    body.extend(instruction(INVOKEVIRTUAL, finish));
    body.push(RETURN);
    class.code(PUBLIC, "onCreate", desc, 2, 2, &body);
    class.finish()
}

fn activity_owner(class: &mut Class) {
    let owner = class.field(PUBLIC | FINAL, "owner", "Landroid/app/Activity;");
    let mut body = class.super_init();
    body.extend([THIS, OBJECT_1]);
    body.extend(instruction(PUTFIELD, owner));
    body.push(RETURN);
    class.code(PUBLIC, "<init>", "(Landroid/app/Activity;)V", 2, 2, &body);
}

pub fn home_actions() -> Vec<u8> {
    let mut class = Class::new(HOME_ACTIONS, "android/view/View$AccessibilityDelegate");
    activity_owner(&mut class);
    let touch = class.class_ref(
        "android/view/accessibility/AccessibilityManager$TouchExplorationStateChangeListener",
    );
    class.interfaces.push(touch);
    class.native(PUBLIC, "onTouchExplorationStateChanged", "(Z)V");

    let info = "(Landroid/view/View;Landroid/view/accessibility/AccessibilityNodeInfo;)V";
    let desc = "(Landroid/view/accessibility/AccessibilityNodeInfo;)V";
    class.native(PRIVATE, "initInfo", desc);
    let parent = class.member_ref(10, class.parent, "onInitializeAccessibilityNodeInfo", info);
    let native = class.member_ref(10, class.name, "initInfo", desc);
    let mut body = vec![THIS, OBJECT_1, OBJECT_2];
    body.extend(instruction(INVOKESPECIAL, parent));
    body.extend([THIS, OBJECT_2]);
    body.extend(instruction(INVOKESPECIAL, native));
    body.push(RETURN);
    class.code(
        PUBLIC,
        "onInitializeAccessibilityNodeInfo",
        info,
        3,
        3,
        &body,
    );

    let action = "(Landroid/view/View;ILandroid/os/Bundle;)Z";
    class.native(PRIVATE, "action", "(I)Z");
    let native = class.member_ref(10, class.name, "action", "(I)Z");
    let parent = class.member_ref(10, class.parent, "performAccessibilityAction", action);
    let mut body = vec![THIS, INT_2];
    body.extend(instruction(INVOKESPECIAL, native));
    body.extend(instruction(IFEQ, 5));
    body.extend([ICONST_1, IRETURN]);
    body.extend([THIS, OBJECT_1, INT_2, OBJECT_3]);
    body.extend(instruction(INVOKESPECIAL, parent));
    body.push(IRETURN);
    class.code(PUBLIC, "performAccessibilityAction", action, 4, 4, &body);
    class.finish()
}

pub fn clock_format() -> Vec<u8> {
    let mut class = Class::new(CLOCK_FORMAT, "android/database/ContentObserver");
    let owner = class.field(PUBLIC | FINAL, "owner", "Landroid/app/Activity;");
    let parent = class.member_ref(10, class.parent, "<init>", "(Landroid/os/Handler;)V");
    let mut init = vec![THIS, OBJECT_2];
    init.extend(instruction(INVOKESPECIAL, parent));
    init.extend([THIS, OBJECT_1]);
    init.extend(instruction(PUTFIELD, owner));
    init.push(RETURN);
    class.code(
        PUBLIC,
        "<init>",
        "(Landroid/app/Activity;Landroid/os/Handler;)V",
        2,
        3,
        &init,
    );
    class.native(PUBLIC, "onChange", "(Z)V");
    class.finish()
}

pub fn activity_receiver(name: &str) -> Vec<u8> {
    let mut class = Class::new(name, "android/content/BroadcastReceiver");
    activity_owner(&mut class);
    class.native(
        PUBLIC,
        "onReceive",
        "(Landroid/content/Context;Landroid/content/Intent;)V",
    );
    class.finish()
}

pub fn torch() -> Vec<u8> {
    let mut class = Class::new(
        TORCH,
        "android/hardware/camera2/CameraManager$TorchCallback",
    );
    activity_owner(&mut class);
    class.native(PUBLIC, "onTorchModeChanged", "(Ljava/lang/String;Z)V");
    class.native(PUBLIC, "onTorchModeUnavailable", "(Ljava/lang/String;)V");
    class.finish()
}

pub fn widget_host() -> Vec<u8> {
    let mut class = Class::new(WIDGET_HOST, "android/appwidget/AppWidgetHost");
    let owner = class.field(PUBLIC | FINAL, "owner", "Landroid/app/Activity;");
    let parent = class.member_ref(10, class.parent, "<init>", "(Landroid/content/Context;I)V");
    let mut init = vec![THIS, OBJECT_1, INT_2];
    init.extend(instruction(INVOKESPECIAL, parent));
    init.extend([THIS, OBJECT_1]);
    init.extend(instruction(PUTFIELD, owner));
    init.push(RETURN);
    class.code(PUBLIC, "<init>", "(Landroid/app/Activity;I)V", 3, 3, &init);
    let view = class.class_ref(WIDGET_VIEW);
    let constructor = class.member_ref(10, view, "<init>", "(Landroid/content/Context;)V");
    let mut create = instruction(NEW, view).to_vec();
    create.extend([DUP, OBJECT_1]);
    create.extend(instruction(INVOKESPECIAL, constructor));
    create.push(ARETURN);
    class.code(
        PUBLIC,
        "onCreateView",
        "(Landroid/content/Context;ILandroid/appwidget/AppWidgetProviderInfo;)Landroid/appwidget/AppWidgetHostView;",
        3,
        4,
        &create,
    );
    class.forward(
        "onProvidersChanged",
        "providers",
        "()V",
        &[],
        Order::AfterSuper,
    );
    class.finish()
}

// RemoteViews can fail inside Android after createView has already returned.
// Retain the framework's own fallback and let Rust see that it was used.
pub fn widget_view() -> Vec<u8> {
    let mut class = Class::new(WIDGET_VIEW, "android/appwidget/AppWidgetHostView");
    let failed = class.field(PUBLIC, "showedError", "Z");
    let descriptor = "(Landroid/content/Context;)V";
    let parent = class.member_ref(10, class.parent, "<init>", descriptor);
    let mut init = vec![THIS, OBJECT_1];
    init.extend(instruction(INVOKESPECIAL, parent));
    init.push(RETURN);
    class.code(PUBLIC, "<init>", descriptor, 2, 2, &init);

    let getter = "()Landroid/view/View;";
    let fallback = class.member_ref(10, class.parent, "getErrorView", getter);
    let mut error = vec![THIS, ICONST_1];
    error.extend(instruction(PUTFIELD, failed));
    error.push(THIS);
    error.extend(instruction(INVOKESPECIAL, fallback));
    error.push(ARETURN);
    class.code(PUBLIC, "getErrorView", getter, 2, 1, &error);
    class.finish()
}

pub fn changes() -> Vec<u8> {
    let mut class = Class::new(CHANGES, "android/content/pm/LauncherApps$Callback");
    activity_owner(&mut class);
    class.native(PRIVATE, "invalidate", "()V");
    class.native(
        PUBLIC,
        "onShortcutsChanged",
        "(Ljava/lang/String;Ljava/util/List;Landroid/os/UserHandle;)V",
    );
    let invalidate = class.member_ref(10, class.name, "invalidate", "()V");
    let mut notify = vec![THIS];
    notify.extend(instruction(INVOKESPECIAL, invalidate));
    notify.push(RETURN);
    let pkg = "(Ljava/lang/String;Landroid/os/UserHandle;)V";
    let packages = "([Ljava/lang/String;Landroid/os/UserHandle;Z)V";
    let suspended = "([Ljava/lang/String;Landroid/os/UserHandle;)V";
    for (name, desc, locals) in [
        ("onPackageAdded", pkg, 3),
        ("onPackageRemoved", pkg, 3),
        ("onPackageChanged", pkg, 3),
        ("onPackagesAvailable", packages, 4),
        ("onPackagesUnavailable", packages, 4),
        ("onPackagesSuspended", suspended, 3),
        ("onPackagesUnsuspended", suspended, 3),
        (
            "onPackagesSuspended",
            "([Ljava/lang/String;Landroid/os/UserHandle;Landroid/os/Bundle;)V",
            4,
        ),
        (
            "onUserConfigChanged",
            "(Landroid/content/pm/LauncherUserInfo;)V",
            2,
        ),
    ] {
        class.code(PUBLIC, name, desc, 1, locals, &notify);
    }
    class.finish()
}
