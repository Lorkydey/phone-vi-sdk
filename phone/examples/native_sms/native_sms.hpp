// SPDX-License-Identifier: MIT
// Optional VISE developer example. Successful delivery permanently changes
// the loaded game's message state, which the next save or autosave records.
// Call only on a VISE script tick after explicit consent for this message.
#pragma once

#include <vise.hpp>
#include <cstdint>

namespace phonesdk::native_sms {

enum class SaveConsent { Denied, ConfirmPermanentWrite };
enum class Result { NotConfirmed, InvalidHash, Unavailable, Refused, Added, UnknownOutcome };

// The ID identifies a VISE extension, not a title function or a story message.
// Require the public name and ID to agree. Never fall back to a game native.
[[nodiscard]] inline Result writeExistingMessageToSave(
    vise::Host host, std::uint64_t messageHash, SaveConsent consent) noexcept {
    if (consent != SaveConsent::ConfirmPermanentWrite) return Result::NotConfirmed;
    if (messageHash == 0 || messageHash > UINT32_MAX) return Result::InvalidHash;
    if (host.check() != VISE_OK || !host.has_capability("script_tick") || !host.has_natives())
        return Result::Unavailable;

    constexpr std::uint64_t addTextMessage = 0x5649534554584D31ULL;
    std::uint64_t resolved = 0;
    if (host.resolve_native_name("VISE::_ADD_TEXT_MESSAGE", &resolved) != VISE_OK ||
        resolved != addTextMessage)
        return Result::Unavailable;

    // VISE checks membership, thread validity and duplicates against the
    // current game data. One argument only. No custom words or sender.
    vise::NativeCall call;
    if (!call.push_u32(static_cast<std::uint32_t>(messageHash))) return Result::InvalidHash;
    const auto status = host.invoke_native(resolved, call);
    if (status == VISE_ERR_NOT_SUPPORTED || status == VISE_ERR_NOT_FOUND ||
        status == VISE_ERR_UNAVAILABLE)
        return Result::Unavailable;
    // Never retry on errors. A failed operation may have reached a save slot.
    if (status != VISE_OK || call.ctx.return_count != 1 || call.return_u64() > 1)
        return Result::UnknownOutcome;
    return call.return_bool() ? Result::Added : Result::Refused;
}

} // namespace phonesdk::native_sms
