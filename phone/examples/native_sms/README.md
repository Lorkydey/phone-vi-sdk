# Add an existing game SMS through VISE

**Developer example. A successful call changes the loaded game's saved messages. The next save or autosave makes that change permanent. VISE provides no undo.** Work on an isolated copy of a save. Story behavior after delivering a message ahead of its scripted appearance is unverified.

[native_sms.hpp](native_sms.hpp) is a standalone C++20 adapter for a VISE plugin. It installs nothing, registers no callbacks and has no path from the PhoneSDK store, application layouts, `actions.json` or `App::sms()`. Normal PhoneSDK messages stay local to the session.

## Requirements

- Supply the public [VISE SDK](https://github.com/letilav0/VISE/tree/74ddbe1121aff1f4c135b77bec94cfd751120e7e/sdk/include) and an ABI-compatible VISE host. The offline test uses ABI 1.6.
- The game profile must support `hooks.text_messages`, as in VISE's [1.0.2.1 profile](https://github.com/letilav0/VISE/blob/74ddbe1121aff1f4c135b77bec94cfd751120e7e/profiles/1.0.2.1.json). The host must expose script ticks, natives and the named VISE extension `VISE::_ADD_TEXT_MESSAGE`.
- Choose a verified 32-bit message hash from the loaded game's existing text message tables. VISE checks whether the message and thread are valid. The game supplies the sender, conversation and text. This API accepts no custom words, recipient or sender.

## Use in a developer plugin

Ask for confirmation for the specific message and save. Consume that request once on the next VISE script tick. Never send on startup, every frame or from a UI callback. Pass the plugin's `vise::Host host` and selected `messageHash` to the adapter.

~~~cpp
using namespace phonesdk::native_sms;
const Result result = writeExistingMessageToSave(
    host, messageHash, SaveConsent::ConfirmPermanentWrite);
~~~

| Result | Meaning |
|---|---|
| `NotConfirmed` | The caller withheld consent. Default-initialized consent denies the request |
| `InvalidHash` | The ID is zero or wider than 32 bits |
| `Unavailable` | The host, capability or exact named extension is missing or unavailable |
| `Refused` | VISE declined the message, for example because it is unknown or already present |
| `Added` | Reopen the game's Messages list or thread to see the read message. A new conversation can appear on both participants' phones |
| `UnknownOutcome` | The call failed or returned an unexpected result. A save slot may already have changed. Stop testing on that copy |

No automatic retries, sound or home notification are provided. See [VISE's persistence notes](https://github.com/letilav0/VISE/blob/74ddbe1121aff1f4c135b77bec94cfd751120e7e/docs/luau-cookbook.md#phone-text-messages) for the refusal cases and save implications.

## Offline test

In an x64 Native Tools Command Prompt, start in this example folder. Set `VISE_INCLUDE` to the directory containing `vise.hpp` and `vise.h`.

~~~bat
cl /nologo /std:c++20 /EHsc /utf-8 /W4 /WX /I"%VISE_INCLUDE%" /Fo"%TEMP%\native_sms_mock.obj" /Fe"%TEMP%\native_sms_mock.exe" mock_test.cpp
"%TEMP%\native_sms_mock.exe"
~~~

The test uses a mock VISE host and a synthetic ID. It checks consent, availability, ABI compatibility, exact dispatch, refusal and error handling. It never loads a game, a save or a VISE binary.
