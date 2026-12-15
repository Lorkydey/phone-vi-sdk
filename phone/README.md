# Mango PhoneSDK host v0.4.0-beta.1

**PhoneSDK**, **App Store** and **Mango Flight** by Lorkydey appear on the native phone home screen. PhoneSDK previews alerts, receives local SMS and lets you answer scripted calls. Mango Flight is a small game where you tap **Lift** to pass through neon gates.

The home card displays alerts. Open PhoneSDK to read the inbox or handle calls. Calls use timed text without voice audio. Communications last for the current session and never enter stock Messages, WhatUp or story saves.

## Build and installation

Use Rust stable on Windows x64 MSVC. Run `./phone/build.ps1` from the repository root. Tests run without the game. The DLL is built separately from Mango's public package. Stop the game before adding or removing this module. The release directory contains the phone host, optional HUD adapter and CLI. If your launcher verifies file hashes, register the new build through your normal update process.

Place `MangoPhone.dll` in the same directory as your other mods in the VODKA mods folder. This custom build targets Xbox 1.0.2.1. Use only one host that modifies the phone home and sandbox views. Do not combine with iFruit Store or another phone framework.

## Customize the phone

The runtime creates `PhoneSDK/apps` and `PhoneSDK/logs` beside the DLL. Restart the game to reload files. The [SDK guide](../docs/PhoneSDK.md) includes complete JSON and C++ examples.

| Location under `mods/PhoneSDK/` | Purpose |
|---|---|
| `studio.json` | Optional contact preset. Copy [studio.json](studio.json) here to edit senders, alerts, SMS and call lines |
| `apps/<slug>/name.txt` and `layout.json` | App display name and layout |
| `apps/<slug>/actions.json` | One alert, SMS, call or page navigation object per selectable action. Omit for C++ button polling |
| `flight-best.txt` | Mango Flight high score, saved locally when leaving the game tile |
| `logs/host.log` | Diagnostics for startup and phone integration |

The host reads up to 32 local apps. Choose one from **App Store → My apps → Pin to home**. Your fourth home tile changes to the chosen app. The App Store can install up to 128 declarative apps, subject to a 1 MiB library limit. Keep the generated `store-library.json` intact. A library conflict or parse error disables writes to protect your data.

## Native HUD

The optional `MangoNotice.asi` adapter runs on the script tick of a compatible [VISE 0.6.0](https://github.com/letilav0/VISE/blob/v0.6.0/docs/ui/c-abi.md) installation with GameUI enabled. Put it in VISE's `plugins` folder. Keep `MangoPhone.dll` in the runner's mods directory. The adapter displays native HUD cards for alerts, SMS and call previews. The home card keeps local history. Without VISE or if GameUI declines a card, the home card remains available. Do not mix multiple loaders without checking their compatibility.

The optional [native message example](examples/native_sms/README.md) is a separate opt-in API for existing story messages. It can change saved progress. The Store and the local SMS feature cannot invoke it.

## Network and storage

Only the Store requests data. It fetches the fixed public GitHub catalog over HTTPS on first open per session and on manual refresh. GitHub receives the request and your IP address. Apps receive no network, file or scripting API. The client rejects redirects and validates the whole catalog before displaying it. The bundled picks and saved apps remain usable offline.

## Check the live integration

1. In free roam, open **PhoneSDK**, choose a contact, send an **Alert** and check its sender on the phone home card.
2. Try **SMS**. Page through the message and check the unread count. Try **Call** and answer, then try declining or waiting 20 seconds for a missed call.
3. Open **Mango Flight**. Select **Start**, tap **Lift**, pause and resume. Leave the app and reopen it to check the best score.

If a tile is missing, check `PhoneSDK/logs/host.log` for signature, launcher and home layout results. Check the external app's slug, title, JSON and action count. A successful build alone cannot verify the runtime scene or navigation.

## Attribution

This standalone library adapts the native iFruit UI host by [ScymicX](https://github.com/ScymicX/iFruit-Store/tree/6546698e70c327a942f649ede466ed570eff0124/host) at commit `6546698e70c327a942f649ede466ed570eff0124`. Its Rust source and derived native interface remain under [GPL-3.0-or-later](LICENSE). Modified by Lorkydey on 2026-12-15. This fork provides the registry, GitHub catalog, native app layouts, game, communication tools, optional HUD adapter and SDK. See [third-party notices](THIRD_PARTY.md). No game assets are bundled.
