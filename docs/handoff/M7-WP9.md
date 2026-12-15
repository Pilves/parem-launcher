---
wp: M7-WP9
date: 2026-12-15
---
Home checks the light and dark schedule on first draw and on return, even if Android has delayed the theme job.
Home and the job share the decision for fixed times and sunrise or sunset. Only a change to a fixed theme writes APP_THEME or invalidates wallpaper work.
Keep the live preference checks and the worker token guard. Manual and system choices stay untouched.
Both scheduled switches and unchanged returns passed on an Android 14 emulator. A physical phone and real daylight saving transitions remain untested.
