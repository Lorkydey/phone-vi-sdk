# Phone VI SDK

**Build apps for the in-game phone.** By [Lorkydey](https://heythomas.dev) · Windows x64 · GTA VI 1.0.2.1 on VODKA · Single player

[Download the beta](https://github.com/Lorkydey/phone-vi-sdk/releases) · [SDK reference](docs/PhoneSDK.md) · [Submit an app](CONTRIBUTING.md) · [Browse the catalog](phone/catalog/apps.json)

## Install

1. Close the game and back up your mod configuration.
2. Extract **MangoPhone.dll** from the Windows package into the active VODKA mods folder. Replace any previous copy with the game closed. Use a single phone host. An installation with a launcher hash check needs the matching launcher configuration.
3. Open the in-game phone in free roam. Open **App Store**, choose **Get** and return to the fourth icon on the home screen.

You can use the phone host independently of Mango Menu. This is an experimental mod. The initial beta has offline validation and still needs in-game testing. Keep your own game, runner and saves separate from this project.

## On the phone

| App | Try it |
| --- | --- |
| **PhoneSDK** | Preview a contact, send a local notification or SMS, and answer a timed text call. Customize the [example contacts](phone/studio.json). |
| **Mango Flight** | Tap **Lift** to glide through neon gates. Aim for the gold dots to build a streak. |
| **App Store** | Browse community apps, install, update and remove them. Choose **My apps** to switch the pinned home icon. |
| **Your app** | Open the pinned app directly from home. Install **Pier**, explore **Night Shift** or play **Pocket Quiz**. |

Opening the Store downloads a public JSON catalog from this repository over HTTPS. Store apps can navigate pages and trigger local phone actions. They have no script execution, custom URLs or direct file access. Installed apps stay available offline.

## Create an app

From the developer kit, run these commands in PowerShell.

~~~powershell
.\phone-app.exe new sunrise
.\phone-app.exe check sunrise
~~~

Edit the three generated files, then copy the folder to `mods/PhoneSDK/apps/sunrise` with the game closed. Reopen the game and choose **App Store → My apps → Pin to home**.

- [Publish your app through a pull request](CONTRIBUTING.md)
- [Design screens and handle buttons with C++17](docs/PhoneSDK.md)
- [Build the host and CLI from source](phone/README.md)
- [Run the C++ mock test](phone/tests/sdk_smoke.cpp)

## Native notifications and messages

[Optional VISE support](phone/README.md#native-hud) delivers HUD cards using the game's own interface. The standard phone inbox, sender names and text calls are local to PhoneSDK. They last for the current session.

The [native Messages example](phone/examples/native_sms/README.md) uses existing game messages and explicitly requires consent for a persistent save change. It is separate from Store apps. No online messaging or real phone service is involved.

## Credits and licensing

The [Rust host and CLI](phone/) adapt [ScymicX’s iFruit Store](https://github.com/ScymicX/iFruit-Store) under [GPL-3.0-or-later](phone/LICENSE). Modified by Lorkydey on 2026-12-15. The [C++ header](include/phone_sdk.h) and example app contributions use the [MIT license](LICENSE). See [dependency notices](phone/THIRD_PARTY.md). This unofficial project contains no game distribution or extracted assets.
