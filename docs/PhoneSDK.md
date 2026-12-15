# Mango PhoneSDK v0.4.0-beta.1

Open the in-game phone to try **PhoneSDK**, **App Store** and **Mango Flight** by Lorkydey. These apps use the game's native phone interface. PhoneSDK lets you preview a contact, send yourself a local alert or SMS, and answer a scripted call. In Mango Flight, select **Start**, then tap **Lift** to pass through the neon gates. Use **Pause** and **Resume** to take a break.

Build and install the [local host](../phone/README.md) separately from the menu. You can edit the built-in contacts, create a small app with JSON, or drive your app from a Windows x64 mod with the [C++17 header](../include/phone_sdk.h).

## Explore the App Store

Opening **App Store** checks the [GitHub catalog](../phone/catalog/apps.json) on a background thread. **Next** and **Prev** browse the catalog. **Get** saves the selected app and pins it on the phone immediately. Return home and select the fourth icon. The apps you already installed work offline. To switch apps, browse **My apps** and use **Pin to home**. You can update individual apps from Discover. **Remove** requires confirmation and only affects apps installed from the catalog.

The [developer guide](../CONTRIBUTING.md) covers the CLI and publishing. The [optional VISE integration](../phone/README.md#native-hud) can deliver HUD cards. [Native SMS](../phone/examples/native_sms/README.md) is a separate, persistent developer API.

## Try a conversation

1. Open **PhoneSDK**. Use **< Contact** and **Contact >** to choose a sender. **Next preview** cycles through the alert, SMS and opening line of the call.
2. Select **Alert** and check the home card. Select **SMS** to open the inbox. Use **Newer** and **Older** to browse. **Mark as read** or **Next part** records the first read.
3. Select **Call**. Answer within 20 seconds to see the scripted lines, or choose **Decline**. After answering, **Hang up** ends the call early. A missed call leaves a home alert.

The home card keeps the 16 latest alerts, including SMS and call previews. PhoneSDK keeps 32 SMS, newest first. Open **PhoneSDK** to read the full text or answer a call from another app. Calls are text-only, with one active call across all apps and 3–8 seconds per line. All communications stay in this session. They use no network or voice audio and never enter story saves, Messages or WhatUp.

## Change the built-in contacts

Copy the [included preset](../phone/studio.json) to `mods/PhoneSDK/studio.json` beside the `apps` folder. Edit the UTF-8 JSON, then restart the game. A minimal preset looks like this.

~~~json
{
  "time": "Now",
  "contacts": [
    {
      "name": "Mandy",
      "alert": "Photo from the pier",
      "sms": "I saved you a seat by the water.",
      "call": ["Hey, can you hear me?", "Look for the blue awning."]
    }
  ]
}
~~~

Supply 1–24 contacts with all four fields. The time is a display label. Limits in UTF-8 bytes are 8 for time, 32 for the sender, 511 for an alert or SMS and 120 for each of 1–8 call lines. Use nonblank single lines and keep the JSON file within 64 KiB.

The host uses bundled contacts when the file is absent or invalid. To change those defaults, edit [studio.json](../phone/studio.json) in the source tree and rebuild. The [studio controller](../phone/src/studio.rs) defines the buttons and preview behavior.

## Register an app

Before starting the game, place the host in the runner's mods directory and create these files for a small counter app.

~~~text
mods/
  MangoPhone.dll
  PhoneSDK/
    apps/
      counter/
        name.txt
        layout.json
~~~

The host reads app folders once at startup, in sorted slug order, with room for **32 local apps**. Use **App Store → My apps → Pin to home** to choose which one appears in the fourth slot. Choose a unique slug of 1–32 lowercase ASCII letters, digits or underscores. The reserved slugs are `phonesdk`, `mango_flight`, `app_store`, `my_apps`, `purgation`, `ifruit_store` and `now_playing`.

Give your app a distinct display name with single spaces so the host can track its alerts and events. Use one UTF-8 line of up to 14 characters in **name.txt**, for example **Counter**. The names PhoneSDK, Mango Flight, App Store, My Apps and Purgation are reserved.

Save this UTF-8 JSON as **layout.json**. Each page supplies one string per field in row order. Here the metric uses two fields and the two buttons use one each.

~~~json
{
  "version": 1,
  "rows": ["metric", "pair"],
  "pages": [["Laps", "0", "Add", "Reset"]]
}
~~~

## Add buttons without C++

For a separate app, create `mods/PhoneSDK/apps/pier/name.txt` containing `Pier`. Save this as `layout.json` in the same folder.

~~~json
{
  "version": 1,
  "rows": ["heading", "trio"],
  "pages": [["At the marina", "Alert", "SMS", "Call"]]
}
~~~

Add `actions.json` beside `layout.json` and `name.txt`. Supply exactly one object per selectable action, in row order and left to right. The heading takes no action and the trio takes three.

~~~json
[
  {"kind":"alert","time":"Now","sender":"Cal","message":"The boat is ready."},
  {"kind":"sms","time":"Now","sender":"Mandy","message":"See you at the pier."},
  {"kind":"call","time":"Now","sender":"Mandy","lines":["Hey, it's me.","Are you on your way?"]}
]
~~~

Restart the game and pin **Pier** from **App Store → My apps**, then open the fourth home icon. Pick a button, then open **PhoneSDK** to check the inbox or answer the call. Use the same text limits as the built-in contacts. The host skips an app with an invalid `actions.json`. Leave the file out to receive button presses in C++ as usual.

## Link pages with JSON

An action such as `{"kind":"page","to":[1,0]}` takes a two-page app from the first page to the second, then back. The array contains one zero-based destination per page, in order. Each page uses the same rows. One action is required per button across the layout. Use the same index to stay on the current page. Page changes are held in memory. [Night Shift](../phone/catalog/apps.json) demonstrates a branching conversation.

## Handle the buttons in C++

Add the repository's include directory to your compiler search path. Call this function once per game tick. Button numbers start at zero and count selectable controls only. The first button adds a lap and the second resets the count.

~~~cpp
#include "phone_sdk.h"

void counterTick() {
    static phonesdk::App app("counter");
    static uint32_t revision = 1;
    static unsigned laps = 0;
    static bool dirty = true;

    if (!app.available()) {
        dirty = true;
        return;
    }
    if (dirty) {
        if (!app.view(revision, {"Laps", std::to_string(laps), "Add", "Reset"})) return;
        dirty = false;
    }
    if (!app.open()) return;
    switch (app.poll(revision)) {
        case 0: ++laps; break;
        case 1: laps = 0; break;
        default: return;
    }
    ++revision;
    dirty = true;
}
~~~

Publish a complete view when its contents change. Keep the revision stable while waiting for input. On a new screen or changed action mapping, advance it before publishing. Polling skips stale presses and returns the first matching button, or **-1** if none is available. The example accepts one press per published view.

## Layout rules

Keep the file within 64 KiB. Supply **version**, **rows** and **pages**, with an optional **theme**. All 1–16 pages share the same rows. Your mod chooses which field values to publish. A layout needs at least one action. Version 1 allows 10 fields and 6 actions, version 2 allows 16 fields and 12 actions.

| Row | Fields in order | Actions |
|---|---|---|
| heading, text | One line | 0 |
| metric, meter | Label, value | 0 |
| action, toggle, switch (v2) | Label, value | 1 |
| button, primary | Label | 1 |
| pair, trio, quad (v2) | One label per button | 2, 3 or 4 |
| stepper | Current choice | 2 |
| slider, range (v2) | Label, percentage | 2 |

Use **On**, **Off** or **Unknown** for toggles and switches. Meters, sliders and ranges take a decimal string from **0** to **100** without a percent sign. The [layout parser](../phone/src/layout.rs) defines the optional theme, available colors and button styles.

Each field must be a nonblank UTF-8 line of at most 511 bytes. Avoid control characters, NUL, line separators and the reserved **IFRUIT_** prefix. The host checks the count and row-specific values against the registered layout.

## API and offline testing

With `phonesdk::App("counter")`, each call looks up the already loaded host. If the DLL, export or layout is missing, queries fail cleanly and can be retried. The SDK never loads a DLL itself.

| Op | App method | Result |
|---|---|---|
| 0 | available() | True when this slug has a registered layout |
| 1 | open() | True while the player has this app open |
| 2 | view(revision, fields) | True when the host accepts all fields |
| 3 | notify(time, message) | Adds an in-game alert, e.g. notify("21:00", "Lap complete"). The time label allows 8 bytes and the message allows 511 |
| 4 | clear() | Removes this app's alerts, SMS, active call and queued communication events |
| 5 | reset() | Resets the view and pending button input. Preserves communications |
| 6 | poll(revision) | Zero-based button index or -1 |
| 7 | notifyFrom(time, sender, message) | Adds a named alert to the home card. The sender allows 32 UTF-8 bytes |
| 8 | sms(time, sender, message) | Delivers an unread SMS to PhoneSDK and shows a home preview |
| 9 | call(time, sender, lines) | Starts one incoming call with 1–8 lines. Returns false if busy |
| 10 | pollEvent() | Removes this app's oldest communication event, or returns `phonesdk::Event::None` |

Operations 0–7 keep their existing wire format for external apps. In v0.3.0, `clear()` also removes the new communication data without reporting a hang-up. Displayed sender names do not affect ownership. Unsupported operations return zero. Older hosts can still show a plain alert with `notify()`.

Send each message or call once. Poll for communication events on the mod tick even when the player has switched from your app to PhoneSDK. This example starts a call after the player marks the SMS as read.

~~~cpp
#include "phone_sdk.h"

// Use a registered external app without actions.json.
static const phonesdk::App pier("pier");

bool onArriveAtPier() {
    return pier.sms("Now", "Mandy", "Are you by the water?");
}

void pierTick() {
    if (pier.pollEvent() == phonesdk::Event::Read) {
        if (!pier.call("Now", "Mandy", {"Hey!", "Look for the blue awning."}))
            pier.notify("Now", "Mandy is by the blue awning.");
    }
}
~~~

| `phonesdk::Event` | Value | Trigger |
|---|---|---|
| None | 0 | Queue empty, unknown result or host unavailable |
| Answered | 1 | The player answered an incoming call |
| Declined | 2 | The player declined before answering |
| Missed | 3 | The 20-second answer window expired |
| Ended | 4 | A connected call finished or the player hung up |
| Read | 5 | A previously unread SMS was marked read |

Events carry the type only. Keep at most one outstanding message if your script needs to associate a read with a specific SMS. The queue retains the last 16 events per app. Home alert previews can be shortened to 384 bytes. The inbox retains the full SMS.

### Wire format

For offline tests construct **phonesdk::App("counter", handler)** with a **phonesdk::Call** function. It receives the same arguments as the host's **MangoPhone_v1** export.

~~~cpp
uint32_t __cdecl handler(uint32_t op, uint32_t revision,
                         const char* data, uint32_t length);
~~~

Read exactly **length** bytes during the call, up to 16,384 bytes. The UTF-8 payload begins with the slug. Separate each following field with one LF byte. Omit the final delimiter and NUL. Only `view` and `poll` pass a revision. The other operations pass zero.

| Op | Fields after the slug |
|---|---|
| 2 | All view fields in row order |
| 3 | Time, message |
| 7, 8 | Time, sender, message |
| 9 | Time, sender, then each call line in order, without a count |
| 0, 1, 4, 5, 6, 10 | None |

For example, operation 9 sends `pier\nNow\nMandy\nHey!\nLook for the blue awning.` with each `\n` representing one LF. Return **1** for true and **0** for false. For `poll` return **0** for no input or the button index plus one. The header translates this result to a zero-based index. For `pollEvent` return the numeric event value above. An explicitly null handler stays disconnected.

## Attribution

The C++ header uses the repository's [MIT license](../LICENSE). The [Rust host](../phone/) adapts [ScymicX's iFruit Store](https://github.com/ScymicX/iFruit-Store) and is separately licensed under [GPL-3.0-or-later](../phone/LICENSE).
