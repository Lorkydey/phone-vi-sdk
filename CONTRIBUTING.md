# Publish a phone app

The Store reads [phone/catalog/apps.json](phone/catalog/apps.json) from the default branch. Each app is a small JSON object with its layout, actions and author. Start by trying an existing example on your phone.

## Make your own

Extract the developer kit or build from source. From the repository root, `./phone/build.ps1` puts **phone-app.exe** in `phone/target/release` on Windows x64. From the folder containing the CLI, run the following in PowerShell.

~~~powershell
.\phone-app.exe new sunrise
.\phone-app.exe check sunrise
.\phone-app.exe submit sunrise YourGitHubName 1 "A morning routine"
~~~

**new** creates a folder with a two-page template. It will refuse to replace an existing folder. Edit **name.txt**, **layout.json** and **actions.json**, then repeat **check**. **submit** prints a validated manifest locally. It never uploads your files.

For a local test, close the game and copy the app folder into `mods/PhoneSDK/apps`. Pin it using **App Store → My apps**. Local folders take precedence. Keep your local test folder outside that directory when testing a catalog install of the same ID.

## Open a pull request

1. Fork the repository and create a feature branch.
2. Append the JSON object printed by **submit** to the **apps** array in [apps.json](phone/catalog/apps.json). For an update, keep the same app ID and increase its integer version.
3. Run `phone-app.exe check-catalog phone/catalog/apps.json` from the repository root with the CLI on PATH. The release includes the same validator used in game.
4. Open a PR describing the app, its actions and how you tested it. A maintainer reviews submissions. The Windows check must pass before merge.
5. After merge, open **App Store → Refresh**. GitHub may cache the file briefly. Users choose **Get** or **Update** for each app.

Keep changes scoped to your app. Submit only material you can share under the MIT license. Please leave game files, personal data, brand impersonation, executable content and advertising out of the catalog.

## Format

| Field | Rule |
| --- | --- |
| id | Unique folder slug of 1–32 lowercase ASCII letters, digits or underscores |
| name | Unique display title, up to 14 characters |
| author | GitHub handle, up to 32 ASCII letters, digits, hyphens or underscores |
| version | Integer from 1 through 999999 |
| summary | One line up to 64 UTF-8 bytes |
| layout | [Native layout](docs/PhoneSDK.md) version 1 or 2 |
| actions | One entry per selectable action, in row order |

Use **page**, **alert**, **sms** or **call**. A page action has a **to** array with one zero-based destination per page. See [Night Shift](phone/catalog/apps.json) for branching. Catalog apps contain data only. Install C++ mods separately.

Each manifest has a 32 KiB compact JSON limit. The entire catalog is limited to 128 apps and 512 KiB. Invalid entries reject the fetch. The on-device library stays intact.
