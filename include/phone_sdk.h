// SPDX-License-Identifier: MIT
// Mango PhoneSDK v0.4.0-beta.1, ABI v1. See docs/PhoneSDK.md for layouts and the wire format.
#pragma once

#include <cstdint>
#include <string>
#include <string_view>
#include <vector>
#ifndef NOMINMAX
#define NOMINMAX
#define PHONESDK_UNDEF_NOMINMAX
#endif
#include <windows.h>
#ifdef PHONESDK_UNDEF_NOMINMAX
#undef PHONESDK_UNDEF_NOMINMAX
#undef NOMINMAX
#endif

namespace phonesdk {

using Call = uint32_t (__cdecl *)(uint32_t op, uint32_t revision, const char* data, uint32_t length);

enum class Event : uint32_t {
    None = 0, Answered = 1, Declined = 2, Missed = 3, Ended = 4, Read = 5
};

class App {
public:
    explicit App(const std::string& slug) : App(slug, &callHost) {}

    // An injected handler never falls back to the live host, even if null.
    App(const std::string& slug, Call handler) : handler_(handler) {
        if (slug.size() >= 1 && slug.size() <= 32 &&
            slug.find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789_") == std::string::npos)
            slug_ = slug;
    }

    bool available() const { return send(0, 0, slug_) == 1; }
    bool open() const { return send(1, 0, slug_) == 1; } // Query only.

    bool view(uint32_t revision, const std::vector<std::string>& fields) const {
        if (slug_.empty() || fields.empty() || fields.size() > 16) return false;
        std::string data = slug_;
        for (const auto& field : fields) {
            if (!validField(field)) return false;
            data += '\n';
            data += field;
        }
        return send(2, revision, data) == 1;
    }

    bool notify(const std::string& time, const std::string& message) const {
        if (slug_.empty() || time.size() > 8 || !validField(time) || !validField(message)) return false;
        return send(3, 0, slug_ + '\n' + time + '\n' + message) == 1;
    }

    // Optional named sender on the phone's local card. The app still owns it.
    bool notifyFrom(const std::string& time, const std::string& sender, const std::string& message) const {
        return namedMessage(7, time, sender, message);
    }

    // Session-local messages and scripted calls inside the PhoneSDK app.
    bool sms(const std::string& time, const std::string& sender, const std::string& message) const {
        return namedMessage(8, time, sender, message);
    }

    bool call(const std::string& time, const std::string& sender,
              const std::vector<std::string>& lines) const {
        if (!validSender(time, sender) || lines.empty() || lines.size() > 8) return false;
        std::string data = slug_ + '\n' + time + '\n' + sender;
        for (const auto& line : lines) {
            if (line.size() > 120 || !validField(line)) return false;
            data += '\n';
            data += line;
        }
        return send(9, 0, data) == 1;
    }

    Event pollEvent() const {
        const uint32_t value = send(10, 0, slug_);
        return value <= static_cast<uint32_t>(Event::Read) ? static_cast<Event>(value) : Event::None;
    }

    bool clear() const { return send(4, 0, slug_) == 1; } // Own alerts, SMS, call and events.
    bool reset() const { return send(5, 0, slug_) == 1; } // View and button input only.

    int poll(uint32_t revision) const {
        const uint32_t button = send(6, revision, slug_);
        return button >= 1 && button <= 12 ? static_cast<int>(button) - 1 : -1;
    }

private:
    bool validSender(const std::string& time, const std::string& sender) const {
        return !slug_.empty() && time.size() <= 8 && sender.size() <= 32 &&
               validField(time) && validField(sender);
    }

    bool namedMessage(uint32_t op, const std::string& time, const std::string& sender,
                      const std::string& message) const {
        if (!validSender(time, sender) || !validField(message)) return false;
        return send(op, 0, slug_ + '\n' + time + '\n' + sender + '\n' + message) == 1;
    }

    static bool validField(const std::string& text) {
        if (text.empty() || text.size() > 511) return false;
        // Validate without changing the original bytes handed to the host.
        wchar_t wide[511];
        const int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text.data(),
                                          static_cast<int>(text.size()), wide, 511);
        if (n <= 0) return false;
        const std::wstring_view line(wide, static_cast<size_t>(n));
        for (wchar_t c : line)
            if (c < 0x20 || (c >= 0x7f && c <= 0x9f) || c == 0x2028 || c == 0x2029) return false;
        constexpr auto spaces = L" \u00a0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007"
                                L"\u2008\u2009\u200a\u202f\u205f\u3000";
        const auto start = line.find_first_not_of(spaces);
        return start != line.npos && line.substr(start, 7) != L"IFRUIT_";
    }

    static uint32_t __cdecl callHost(uint32_t op, uint32_t revision, const char* data, uint32_t length) {
        // Resolve on demand. A late host can appear after this App was created.
        const auto module = GetModuleHandleW(L"MangoPhone.dll");
        if (!module) return 0;
        const auto call = reinterpret_cast<Call>(reinterpret_cast<void*>(GetProcAddress(module, "MangoPhone_v1")));
        return call ? call(op, revision, data, length) : 0;
    }

    uint32_t send(uint32_t op, uint32_t revision, const std::string& data) const {
        if (!handler_ || slug_.empty() || data.size() > 16384) return 0;
        return handler_(op, revision, data.data(), static_cast<uint32_t>(data.size()));
    }

    std::string slug_;
    Call handler_;
};

} // namespace phonesdk
