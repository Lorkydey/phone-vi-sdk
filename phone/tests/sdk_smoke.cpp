// SPDX-License-Identifier: MIT
// Offline test of the public C++ header. From the repository root in an
// x64 Native Tools Command Prompt for Visual Studio, run these two commands.
// cl /nologo /std:c++17 /EHsc /utf-8 /W4 /WX /Fo"%TEMP%\mango_sdk_smoke.obj" /Fe"%TEMP%\mango_sdk_smoke.exe" phone\tests\sdk_smoke.cpp
// "%TEMP%\mango_sdk_smoke.exe"
//
// The mock is passed directly to App. No DLL, game or external service is used.
#include "../../include/phone_sdk.h"

#include <cstdio>
#include <cstdlib>

namespace {
using phonesdk::App;
using phonesdk::Event;

// Keep checks active under /DNDEBUG as well as a developer build.
void check(bool ok, const char* expr, int line) {
    if (!ok) {
        std::fprintf(stderr, "sdk_smoke.cpp(%d): %s failed\n", line, expr);
        std::exit(EXIT_FAILURE);
    }
}
#define CHECK(expr) check((expr), #expr, __LINE__)

struct Mock {
    uint32_t reply = 1;
    uint32_t calls = 0;
    uint32_t op = 0;
    uint32_t revision = 0;
    std::string payload;
} host;

uint32_t __cdecl receive(uint32_t op, uint32_t revision, const char* data, uint32_t length) {
    CHECK(data && length >= 1 && length <= 16384);
    ++host.calls;
    host.op = op;
    host.revision = revision;
    host.payload.assign(data, length);
    return host.reply;
}

void expect(uint32_t op, const std::string& payload = "pier", uint32_t revision = 0) {
    CHECK(host.op == op);
    CHECK(host.payload == payload);
    CHECK(host.revision == revision);
}

void wireFormat(const App& app) {
    CHECK(app.available());
    expect(0);
    CHECK(app.open());
    expect(1);
    CHECK(app.view(99, {"Laps", "0", "Add", "Reset"}));
    expect(2, "pier\nLaps\n0\nAdd\nReset", 99);
    CHECK(app.notify("Now", "Game on"));
    expect(3, "pier\nNow\nGame on");
    CHECK(app.clear());
    expect(4);
    CHECK(app.reset());
    expect(5);
    CHECK(app.poll(101) == 0);
    expect(6, "pier", 101);
    CHECK(app.notifyFrom("Now", "Cal", "Hello"));
    expect(7, "pier\nNow\nCal\nHello");
    CHECK(app.sms("10:21", "Renée", "By the pier?"));
    expect(8, "pier\n10:21\nRenée\nBy the pier?");
    CHECK(app.call("Now", "Cal", {"Hello?", "Got time?"}));
    expect(9, "pier\nNow\nCal\nHello?\nGot time?");
    CHECK(host.calls == 10);

    host.reply = 0;
    for (const Event event : {Event::None, Event::Answered, Event::Declined,
                              Event::Missed, Event::Ended, Event::Read}) {
        CHECK(app.pollEvent() == event);
        expect(10);
        ++host.reply;
    }
    CHECK(app.pollEvent() == Event::None); // Unknown event 6.
    host.reply = 12;
    CHECK(app.poll(101) == 11);
    host.reply = 13;
    CHECK(app.poll(101) == -1);
    host.reply = 0;
    CHECK(app.poll(101) == -1);
    CHECK(!app.sms("Now", "Cal", "Hi"));
    CHECK(!app.call("Now", "Cal", {"Hi"}));
    host.reply = 1;
}

void fieldLimits(const App& app) {
    const std::string sender(32, 's'), body(511, 'm'), line(120, 'x');
    std::vector<std::string> lines(8, line);
    CHECK(app.sms("12:12:12", sender, body));
    CHECK(app.call("12:12:12", sender, lines));
    CHECK(app.call("Now", sender, {std::string(118, 'x') + "é"}));
    CHECK(app.view(1, std::vector<std::string>(16, body)));
    CHECK(App(std::string(32, 'a'), receive).available());
    const auto accepted = host.calls;
    CHECK(!app.sms("12:12:123", sender, body));
    CHECK(!app.sms("Now", sender + "a", body));
    CHECK(!app.sms("Now", sender, body + "a"));
    CHECK(!app.call("Now", sender, {}));
    CHECK(!app.call("Now", sender, {std::string(119, 'x') + "é"}));
    lines.push_back("extra");
    CHECK(!app.call("Now", sender, lines));
    CHECK(!app.view(1, {}));
    CHECK(!app.view(1, std::vector<std::string>(17, body)));
    for (const auto& bad : std::vector<std::string>{
             "", " ", "\u00a0IFRUIT_ROW_0", "a\nb", "a\rb", std::string("x\0b", 3),
             "\xFF", "\u2028", "\u2029"}) {
        CHECK(!app.call("Now", sender, {line, bad}));
        CHECK(!app.sms("Now", sender, bad));
        CHECK(!app.sms(bad, sender, body));
        CHECK(!app.notifyFrom("Now", bad, "Hi"));
        CHECK(!app.call("Now", bad, {"x"}));
    }
    for (const auto& slug : std::vector<std::string>{"", "Invalid", "a/b", std::string(33, 'a')}) {
        const App invalid(slug, receive);
        CHECK(!invalid.available());
        CHECK(invalid.pollEvent() == Event::None);
    }
    const App disconnected("pier", nullptr);
    CHECK(!disconnected.available());
    CHECK(!disconnected.clear());
    CHECK(disconnected.pollEvent() == Event::None);
    CHECK(host.calls == accepted); // No malformed input reached the ABI.
}
} // namespace

int main() {
    const App app("pier", receive);
    wireFormat(app);
    fieldLimits(app);
    std::puts("PhoneSDK header OK: operations 0-10, byte limits, validation and fallbacks");
}
