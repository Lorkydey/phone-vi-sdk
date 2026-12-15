// SPDX-License-Identifier: MIT
// Offline VISE ABI test. All message IDs here are synthetic mock inputs.
#include "native_sms.hpp"
#include <cstdio>
#include <cstdlib>

namespace {
using namespace phonesdk::native_sms;
constexpr auto consent = SaveConsent::ConfirmPermanentWrite;
constexpr std::uint32_t fixture = 0xabcdef01u;

void check(bool value, int line) {
    if (!value) {
        std::fprintf(stderr, "mock_test.cpp(%d): check failed\n", line);
        std::exit(EXIT_FAILURE);
    }
}
#define CHECK(expr) check((expr), __LINE__)

struct Fake {
    bool scriptTick = true;
    bool natives = true;
    std::uint64_t id = 0x5649534554584D31ULL;
    vise_status_t status = VISE_OK;
    std::uint32_t count = 1;
    std::uint64_t result = 1;
    int invocations = 0;
};

vise_status_t VISE_CALL capability(void* ctx, vise_str_view_t name, std::int32_t* present) {
    const auto& fake = *static_cast<Fake*>(ctx);
    const auto feature = vise::view(name);
    *present = (feature == "script_tick" && fake.scriptTick) ||
               (feature == "natives" && fake.natives);
    return VISE_OK;
}

vise_status_t VISE_CALL resolve(void* ctx, vise_str_view_t name, std::uint64_t* id) {
    CHECK(vise::view(name) == "VISE::_ADD_TEXT_MESSAGE");
    *id = static_cast<Fake*>(ctx)->id;
    return *id ? VISE_OK : VISE_ERR_NOT_FOUND;
}

vise_status_t VISE_CALL invoke(void* ctx, std::uint64_t id, vise_native_ctx_v1* call) {
    auto& fake = *static_cast<Fake*>(ctx);
    ++fake.invocations;
    CHECK(id == 0x5649534554584D31ULL);
    CHECK(call && call->size == sizeof(*call) && call->arg_count == 1);
    CHECK(call->args[0] == fixture && call->return_count == 0);
    call->return_count = fake.count;
    call->returns[0] = fake.result;
    return fake.status;
}
} // namespace

int main() {
    Fake fake;
    vise_host_api_v1 api{};
    api.size = sizeof(api);
    api.abi_major = VISE_ABI_MAJOR;
    api.abi_minor = VISE_ABI_MINOR;
    api.ctx = &fake;
    api.query_capability = capability;
    api.resolve_native_name = resolve;
    api.invoke_native = invoke;
    const vise::Host host(&api);
    const auto send = [&] { return writeExistingMessageToSave(host, fixture, consent); };
    CHECK(writeExistingMessageToSave({}, fixture, consent) == Result::Unavailable);
    CHECK(writeExistingMessageToSave(host, fixture, SaveConsent{}) == Result::NotConfirmed);
    CHECK(writeExistingMessageToSave(host, 0, consent) == Result::InvalidHash);
    CHECK(writeExistingMessageToSave(host, 0x1abcdef01ULL, consent) == Result::InvalidHash);
    api.abi_major = 0;
    CHECK(send() == Result::Unavailable);
    api.abi_major = VISE_ABI_MAJOR;
    fake.scriptTick = false;
    CHECK(send() == Result::Unavailable);
    fake.scriptTick = true;
    fake.natives = false;
    CHECK(send() == Result::Unavailable);
    fake.natives = true;
    fake.id = 0;
    CHECK(send() == Result::Unavailable);
    fake.id = 1;
    CHECK(send() == Result::Unavailable);
    CHECK(fake.invocations == 0);

    fake.id = 0x5649534554584D31ULL;
    CHECK(send() == Result::Added);
    fake.result = 0;
    CHECK(send() == Result::Refused);
    fake.result = 2;
    CHECK(send() == Result::UnknownOutcome);
    fake.count = 0;
    CHECK(send() == Result::UnknownOutcome);
    fake.status = VISE_ERR_UNAVAILABLE;
    CHECK(send() == Result::Unavailable);
    fake.status = VISE_ERR_INTERNAL;
    CHECK(send() == Result::UnknownOutcome);
    CHECK(fake.invocations == 6);
    std::puts("Native SMS developer example OK (mock host only)");
}
