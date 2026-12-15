import android.app.UiAutomation;
import android.graphics.Rect;
import android.os.Build;
import android.os.HandlerThread;
import android.os.Looper;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.lang.reflect.Constructor;
import java.nio.charset.StandardCharsets;

/**
 * The uiautomator dump, plus what it leaves out and parity needs: heading,
 * state description, and the full accessibility action list. Same element
 * and attribute names as uiautomator, so lib.sh reads either.
 * Run with app_process as the shell user (as scrcpy does); the UiAutomation
 * constructor and connection class are not public API, hence reflection.
 */
public final class A11yDump {
    public static void main(String[] args) throws Exception {
        boolean settle = args.length == 1 && args[0].equals("settle");
        // The accessibility client builds its handler on the main looper.
        Looper.prepareMainLooper();
        HandlerThread thread = new HandlerThread("parity-a11y");
        thread.start();
        Class<?> connectionClass = Class.forName("android.app.UiAutomationConnection");
        Constructor<?> newConnection = connectionClass.getDeclaredConstructor();
        newConnection.setAccessible(true);
        Object connection = newConnection.newInstance();
        Class<?> iConnection = Class.forName("android.app.IUiAutomationConnection");
        Constructor<UiAutomation> newAutomation =
                UiAutomation.class.getDeclaredConstructor(Looper.class, iConnection);
        newAutomation.setAccessible(true);
        UiAutomation automation = newAutomation.newInstance(thread.getLooper(), connection);
        UiAutomation.class.getDeclaredMethod("connect").invoke(automation);
        try {
            String xml = args.length == 3 && args[0].equals("camera")
                    ? cameraAction(automation, args[1], args[2])
                    : snapshot(automation, args.length == 0 || !args[0].equals("fast"));
            // Capture consecutive trees in the same process, clearing Android's
            // accessibility cache between them. The host falls back to fresh
            // processes if cache invalidation is unavailable.
            if (settle) {
                for (int attempt = 2; attempt <= 12; attempt++) {
                    if (Build.VERSION.SDK_INT < 34 || !automation.clearCache()) {
                        System.err.println("no-cache-reset");
                        break;
                    }
                    Thread.sleep(200);
                    String previous = xml;
                    xml = snapshot(automation, true);
                    if (xml.equals(previous)) break;
                    if (attempt == 12) System.err.println("unsettled");
                }
            }
            Writer writer = new OutputStreamWriter(System.out, StandardCharsets.UTF_8);
            writer.write(xml);
            writer.flush();
        } finally {
            UiAutomation.class.getDeclaredMethod("disconnect").invoke(automation);
            thread.quit();
        }
        System.exit(0);
    }

    // Keep UiAutomation connected throughout the swipe and row binding.
    // ListView may skip its accessibility delegate if no client is present.
    private static String cameraAction(UiAutomation automation, String pkg, String action) throws Exception {
        AccessibilityAction requested;
        if ("click".equals(action)) requested = AccessibilityAction.ACTION_CLICK;
        else if ("long-click".equals(action)) requested = AccessibilityAction.ACTION_LONG_CLICK;
        else throw new IllegalArgumentException("Unknown Camera action");
        System.out.println("ready");
        System.out.flush();
        String observed = "Camera was absent";
        for (int attempt = 0; attempt < 80; attempt++) {
            Thread.sleep(250);
            if (Build.VERSION.SDK_INT >= 34) automation.clearCache();
            AccessibilityNodeInfo root = automation.getRootInActiveWindow();
            if (root == null || !pkg.equals(root.getPackageName())) continue;
            for (AccessibilityNodeInfo row : root.findAccessibilityNodeInfosByText("Camera")) {
                if (!"Camera".equals(String.valueOf(row.getText())) || !row.isVisibleToUser()
                        || !pkg.equals(row.getPackageName())) continue;
                if (!row.getActionList().contains(requested)) {
                    AccessibilityNodeInfo parent = row.getParent();
                    if (parent != null && !parent.isScrollable() && pkg.equals(parent.getPackageName())
                            && parent.getActionList().contains(requested)) row = parent;
                }
                observed = "focusable=" + row.isFocusable() + " actions=" + row.getActionList();
                if (!row.getActionList().contains(requested)) continue;
                if (!row.performAction(requested.getId())) throw new IllegalStateException(action + " rejected");
                return observed + "\nperformed=" + action + "\n";
            }
        }
        throw new IllegalStateException(action + " unavailable: " + observed);
    }

    private static String snapshot(UiAutomation automation, boolean idle) throws Exception {
        try {
            // The input method can send events on every cursor blink.
            // Settle still requires two equal snapshots at least 200 ms apart.
            if (idle) automation.waitForIdle(150, 1200);
        } catch (Exception busy) {
            // An animating screen is still dumped; settle() in lib.sh retries.
        }
        AccessibilityNodeInfo root = null;
        for (int i = 0; i < 20 && root == null; i++) {
            root = automation.getRootInActiveWindow();
            if (root == null) Thread.sleep(100);
        }
        if (root == null) throw new IllegalStateException("no active window");
        StringBuilder xml = new StringBuilder("<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>");
        // UiAutomation has no rotation getter; the window manager has one.
        Object windows = Class.forName("android.view.IWindowManager$Stub")
                .getMethod("asInterface", android.os.IBinder.class)
                .invoke(null, Class.forName("android.os.ServiceManager")
                        .getMethod("getService", String.class).invoke(null, "window"));
        Object rotation = windows.getClass().getMethod("getDefaultDisplayRotation").invoke(windows);
        xml.append("<hierarchy rotation=\"").append(rotation).append("\">");
        node(xml, root, 0);
        xml.append("</hierarchy>\n");
        return xml.toString();
    }

    private static void node(StringBuilder xml, AccessibilityNodeInfo node, int index) {
        Rect bounds = new Rect();
        node.getBoundsInScreen(bounds);
        StringBuilder actions = new StringBuilder();
        for (AccessibilityAction action : node.getActionList()) {
            if (actions.length() > 0) actions.append('|');
            // A label on a standard action is what a screen reader announces
            // ("double tap to open"), so it is part of the action.
            CharSequence label = action.getLabel();
            actions.append(actionName(action.getId()));
            if (label != null) actions.append('=').append(label);
        }
        xml.append("<node index=\"").append(index).append('"');
        attr(xml, "text", node.getText());
        attr(xml, "resource-id", node.getViewIdResourceName());
        attr(xml, "class", node.getClassName());
        attr(xml, "package", node.getPackageName());
        attr(xml, "content-desc", node.getContentDescription());
        attr(xml, "checkable", node.isCheckable());
        attr(xml, "checked", node.isChecked());
        attr(xml, "clickable", node.isClickable());
        attr(xml, "enabled", node.isEnabled());
        attr(xml, "focusable", node.isFocusable());
        attr(xml, "focused", node.isFocused());
        attr(xml, "scrollable", node.isScrollable());
        attr(xml, "long-clickable", node.isLongClickable());
        attr(xml, "password", node.isPassword());
        attr(xml, "selected", node.isSelected());
        attr(xml, "visible", node.isVisibleToUser());
        attr(xml, "heading", node.isHeading());
        attr(xml, "screen-reader-focusable", node.isScreenReaderFocusable());
        attr(xml, "important", node.isImportantForAccessibility());
        attr(xml, "state-description", Build.VERSION.SDK_INT >= 30 ? node.getStateDescription() : null);
        attr(xml, "pane-title", node.getPaneTitle());
        attr(xml, "hint", node.getHintText());
        attr(xml, "tooltip", node.getTooltipText());
        attr(xml, "error", node.getError());
        attr(xml, "actions", actions);
        attr(xml, "bounds", "[" + bounds.left + "," + bounds.top + "][" + bounds.right + "," + bounds.bottom + "]");
        xml.append('>');
        for (int i = 0; i < node.getChildCount(); i++) {
            AccessibilityNodeInfo child = node.getChild(i);
            if (child != null) node(xml, child, i);
        }
        xml.append("</node>");
    }

    private static String actionName(int id) {
        switch (id) {
            case AccessibilityNodeInfo.ACTION_CLICK: return "click";
            case AccessibilityNodeInfo.ACTION_LONG_CLICK: return "long-click";
            case AccessibilityNodeInfo.ACTION_FOCUS: return "focus";
            case AccessibilityNodeInfo.ACTION_CLEAR_FOCUS: return "clear-focus";
            case AccessibilityNodeInfo.ACTION_SELECT: return "select";
            case AccessibilityNodeInfo.ACTION_CLEAR_SELECTION: return "clear-selection";
            case AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS: return "a11y-focus";
            case AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS: return "clear-a11y-focus";
            case AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY: return "next-granularity";
            case AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY: return "previous-granularity";
            case AccessibilityNodeInfo.ACTION_NEXT_HTML_ELEMENT: return "next-html";
            case AccessibilityNodeInfo.ACTION_PREVIOUS_HTML_ELEMENT: return "previous-html";
            case AccessibilityNodeInfo.ACTION_SCROLL_FORWARD: return "scroll-forward";
            case AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD: return "scroll-backward";
            case AccessibilityNodeInfo.ACTION_COPY: return "copy";
            case AccessibilityNodeInfo.ACTION_PASTE: return "paste";
            case AccessibilityNodeInfo.ACTION_CUT: return "cut";
            case AccessibilityNodeInfo.ACTION_SET_SELECTION: return "set-selection";
            case AccessibilityNodeInfo.ACTION_EXPAND: return "expand";
            case AccessibilityNodeInfo.ACTION_COLLAPSE: return "collapse";
            case AccessibilityNodeInfo.ACTION_DISMISS: return "dismiss";
            case AccessibilityNodeInfo.ACTION_SET_TEXT: return "set-text";
            default:
                // Standard actions above 0x200000 (show on screen, scroll to
                // position, context click, IME enter, drag...) by their name.
                for (AccessibilityAction known : new AccessibilityAction[] {
                        AccessibilityAction.ACTION_SHOW_ON_SCREEN, AccessibilityAction.ACTION_SCROLL_TO_POSITION,
                        AccessibilityAction.ACTION_SCROLL_UP, AccessibilityAction.ACTION_SCROLL_DOWN,
                        AccessibilityAction.ACTION_SCROLL_LEFT, AccessibilityAction.ACTION_SCROLL_RIGHT,
                        AccessibilityAction.ACTION_CONTEXT_CLICK, AccessibilityAction.ACTION_SET_PROGRESS,
                        AccessibilityAction.ACTION_SHOW_TOOLTIP, AccessibilityAction.ACTION_HIDE_TOOLTIP,
                        Build.VERSION.SDK_INT >= 30 ? AccessibilityAction.ACTION_PRESS_AND_HOLD : null,
                        Build.VERSION.SDK_INT >= 30 ? AccessibilityAction.ACTION_IME_ENTER : null,
                        AccessibilityAction.ACTION_PAGE_UP, AccessibilityAction.ACTION_PAGE_DOWN,
                        Build.VERSION.SDK_INT >= 32 ? AccessibilityAction.ACTION_DRAG_START : null,
                        Build.VERSION.SDK_INT >= 32 ? AccessibilityAction.ACTION_DRAG_DROP : null,
                        Build.VERSION.SDK_INT >= 32 ? AccessibilityAction.ACTION_DRAG_CANCEL : null,
                        Build.VERSION.SDK_INT >= 33 ? AccessibilityAction.ACTION_SHOW_TEXT_SUGGESTIONS : null,
                        Build.VERSION.SDK_INT >= 34 ? AccessibilityAction.ACTION_SCROLL_IN_DIRECTION : null}) {
                    if (known != null && known.getId() == id) return "std:" + known.toString().replaceAll("^AccessibilityAction: ([A-Z_]+).*$", "$1");
                }
                return "custom";
        }
    }

    private static void attr(StringBuilder xml, String name, Object value) {
        xml.append(' ').append(name).append("=\"");
        String text = value == null ? "" : value.toString();
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            switch (c) {
                case '&': xml.append("&amp;"); break;
                case '<': xml.append("&lt;"); break;
                case '>': xml.append("&gt;"); break;
                case '"': xml.append("&quot;"); break;
                case '\n': xml.append("&#10;"); break;
                default:
                    if (c < 0x20) xml.append("&#").append((int) c).append(';');
                    else xml.append(c);
            }
        }
        xml.append('"');
    }
}
