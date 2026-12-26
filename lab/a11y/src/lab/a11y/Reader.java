package lab.a11y;

import android.accessibilityservice.AccessibilityService;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Rect;
import android.os.Build;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Base64;
import android.util.Log;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import android.view.accessibility.AccessibilityWindowInfo;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONArray;
import org.json.JSONObject;

/** Writes down events and runs node actions sent by broadcast. It never touches the screen. */
public class Reader extends AccessibilityService {
    private static final ArrayList<String> LOG = new ArrayList<>();
    private BroadcastReceiver commands;

    static void note(String kind, String text) {
        synchronized (LOG) { LOG.add(SystemClock.uptimeMillis() + " " + kind + " " + text.replace("\n", " / ")); }
        Log.i("LABA11Y", kind + " " + text);
    }

    private static String s(CharSequence c) { return c == null ? "" : c.toString(); }
    private static String shortName(CharSequence c) { String t = s(c); return t.substring(t.lastIndexOf('.') + 1); }

    @Override public void onInterrupt() { }

    @Override public void onAccessibilityEvent(AccessibilityEvent e) {
        int type = e.getEventType(), change = e.getContentChangeTypes();
        String pkg = s(e.getPackageName());
        if (type == AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED) {
            AccessibilityNodeInfo n = e.getSource();
            boolean live = n != null && n.getLiveRegion() != 0;
            if (!live && (change & ~(AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE | AccessibilityEvent.CONTENT_CHANGE_TYPE_TEXT
                    | AccessibilityEvent.CONTENT_CHANGE_TYPE_CONTENT_DESCRIPTION)) == 0) return;
            note(live ? "LIVE" : "CHANGED", change + " " + pkg + " " + (n == null ? "" : line(n)));
            return;
        }
        String name = AccessibilityEvent.eventTypeToString(type).replace("TYPE_", "");
        AccessibilityNodeInfo n = type == AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED || type == AccessibilityEvent.TYPE_VIEW_FOCUSED ? e.getSource() : null;
        note(name, pkg + " " + shortName(e.getClassName()) + " text=" + e.getText() + " desc=" + s(e.getContentDescription())
                + (change != 0 ? " change=" + change : "") + (n != null ? " node=" + line(n) : ""));
    }

    private static String line(AccessibilityNodeInfo n) {
        Rect b = new Rect(); n.getBoundsInScreen(b);
        return shortName(n.getClassName()) + "{" + s(n.getText()) + "|" + s(n.getContentDescription()) + "}" + b.toShortString();
    }

    @Override protected void onServiceConnected() {
        if (commands != null) return;
        note("CONNECTED", getClass().getSimpleName());
        commands = new BroadcastReceiver() {
            @Override public void onReceive(Context context, Intent intent) {
                String out;
                try { out = run(intent.getStringExtra("c"), intent.getStringExtra("q")); }
                catch (Exception e) { out = "{\"error\":" + JSONObject.quote(e.toString()) + "}"; }
                setResultData(Base64.encodeToString(out.getBytes(StandardCharsets.UTF_8), Base64.NO_WRAP));
            }
        };
        registerReceiver(commands, new IntentFilter("lab." + getClass().getSimpleName()));
    }

    @Override public void onDestroy() { if (commands != null) unregisterReceiver(commands); commands = null; super.onDestroy(); }

    private String run(String command, String q) throws Exception {
        JSONObject o = q == null ? new JSONObject() : new JSONObject(new String(Base64.decode(q, Base64.DEFAULT), StandardCharsets.UTF_8));
        switch (command) {
            case "ping": return "{\"up\":true}";
            case "log": synchronized (LOG) { JSONArray a = new JSONArray(LOG); LOG.clear(); return a.toString(); }
            case "dump": return dump().toString();
            case "act": return act(o).toString();
            case "commit": return "{\"ok\":" + Keys.commit(o.optString("text")) + "}";
            case "global": return "{\"ok\":" + performGlobalAction(o.getInt("n")) + "}";
            default: throw new IllegalArgumentException(command);
        }
    }

    private JSONArray dump() throws Exception {
        JSONArray out = new JSONArray();
        for (AccessibilityWindowInfo w : getWindows()) {
            AccessibilityNodeInfo r = w.getRoot();
            JSONObject o = new JSONObject();
            o.put("type", w.getType()); o.put("title", s(w.getTitle())); o.put("active", w.isActive()); o.put("focused", w.isFocused());
            o.put("a11yFocused", w.isAccessibilityFocused()); o.put("layer", w.getLayer());
            JSONArray nodes = new JSONArray();
            if (r != null) { o.put("pkg", s(r.getPackageName())); walk(r, nodes, 0); }
            o.put("nodes", nodes); out.put(o);
        }
        return out;
    }

    private void walk(AccessibilityNodeInfo n, JSONArray out, int depth) throws Exception {
        Rect b = new Rect(); n.getBoundsInScreen(b);
        JSONObject o = new JSONObject();
        o.put("d", depth); o.put("text", s(n.getText())); o.put("desc", s(n.getContentDescription())); o.put("hint", s(n.getHintText()));
        o.put("class", s(n.getClassName())); o.put("pkg", s(n.getPackageName())); o.put("pane", s(n.getPaneTitle()));
        if (Build.VERSION.SDK_INT >= 30) o.put("state", s(n.getStateDescription()));
        StringBuilder flags = new StringBuilder();
        flag(flags, n.isVisibleToUser(), "visible"); flag(flags, n.isClickable(), "click"); flag(flags, n.isLongClickable(), "long");
        flag(flags, n.isCheckable(), "checkable"); flag(flags, n.isChecked(), "checked"); flag(flags, n.isFocusable(), "focusable");
        flag(flags, n.isFocused(), "focused"); flag(flags, n.isAccessibilityFocused(), "a11yfocused"); flag(flags, n.isEnabled(), "enabled");
        flag(flags, n.isHeading(), "heading"); flag(flags, n.isScreenReaderFocusable(), "srf"); flag(flags, n.isImportantForAccessibility(), "important");
        flag(flags, n.isSelected(), "selected"); flag(flags, n.isScrollable(), "scroll"); flag(flags, n.getLiveRegion() != 0, "live");
        flag(flags, n.isShowingHintText(), "hinting"); flag(flags, n.isEditable(), "edit");
        o.put("flags", flags.toString().trim());
        JSONArray actions = new JSONArray();
        for (AccessibilityAction a : n.getActionList())
            actions.put(Integer.toHexString(a.getId()) + (a.getLabel() == null ? "" : ":" + a.getLabel()));
        o.put("actions", actions);
        AccessibilityNodeInfo.CollectionInfo c = n.getCollectionInfo();
        if (c != null) o.put("collection", c.getRowCount() + "x" + c.getColumnCount());
        o.put("b", new JSONArray(new int[] {b.left, b.top, b.right, b.bottom}));
        out.put(o);
        for (int i = 0; i < n.getChildCount(); i++) { AccessibilityNodeInfo k = n.getChild(i); if (k != null) walk(k, out, depth + 1); }
    }

    private static void flag(StringBuilder out, boolean on, String name) { if (on) out.append(name).append(' '); }

    /** Finds one node by its words and performs an action on it or on the nearest parent that offers it. */
    private JSONObject act(JSONObject q) throws Exception {
        List<AccessibilityNodeInfo> hits = new ArrayList<>();
        String text = q.optString("text"), how = q.optString("how", "first"), pkg = q.optString("pkg"), cls = q.optString("cls");
        for (AccessibilityWindowInfo w : getWindows()) {
            AccessibilityNodeInfo r = w.getRoot();
            if (r == null || !pkg.isEmpty() && !pkg.contentEquals(s(r.getPackageName()))) continue;
            collect(r, text, "first", cls, hits);
            if (hits.isEmpty() && how.equals("in")) collect(r, text, how, cls, hits);
            if (!hits.isEmpty()) break;
        }
        JSONObject out = new JSONObject();
        int nth = q.optInt("nth");
        out.put("hits", hits.size());
        if (hits.size() <= nth) return out.put("ok", false);
        AccessibilityNodeInfo n = hits.get(nth);
        out.put("node", line(n));
        String act = q.optString("do", "click"), label = q.optString("label");
        int id = act.equals("click") ? 0x10 : act.equals("long") ? 0x20 : act.equals("fwd") ? 0x1000 : act.equals("back") ? 0x2000
                : act.equals("a11yfocus") ? 0x40 : act.equals("focus") ? 1 : act.equals("settext") ? 0x200000 : 0;
        if (act.equals("find")) return out.put("ok", true);
        if (id == 0x40) {
            // A screen reader stops at the control around a label, or at the label itself.
            AccessibilityNodeInfo stop = n;
            for (AccessibilityNodeInfo on = n; on != null; on = on.getParent())
                if (on.isClickable() || on.isLongClickable() || on.isScreenReaderFocusable()) { stop = on; break; }
            out.put("on", line(stop));
            return out.put("ok", stop.isAccessibilityFocused() || stop.performAction(id));
        }
        for (AccessibilityNodeInfo on = n; on != null; on = on.getParent()) {
            for (AccessibilityAction a : on.getActionList()) {
                if (id != 0 ? a.getId() != id : !label.equals(s(a.getLabel()))) continue;
                Bundle args = null;
                if (id == 0x200000) { args = new Bundle(); args.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, q.optString("value")); }
                out.put("on", line(on));
                return out.put("ok", on.performAction(a.getId(), args));
            }
        }
        return out.put("ok", false).put("why", "no such action");
    }

    private void collect(AccessibilityNodeInfo n, String text, String how, String cls, List<AccessibilityNodeInfo> out) {
        if (!n.isVisibleToUser()) return;
        boolean hit = cls.isEmpty() || s(n.getClassName()).endsWith(cls);
        if (hit && !text.isEmpty()) {
            hit = false;
            for (String t : new String[] {s(n.getText()), s(n.getContentDescription())}) {
                String first = t.split("\n")[0];
                if (!t.isEmpty() && (t.equals(text) || first.equals(text) || how.equals("in") && t.toLowerCase().contains(text.toLowerCase()))) hit = true;
            }
        }
        if (hit) out.add(n);
        for (int i = 0; i < n.getChildCount(); i++) { AccessibilityNodeInfo k = n.getChild(i); if (k != null) collect(k, text, how, cls, out); }
    }
}
