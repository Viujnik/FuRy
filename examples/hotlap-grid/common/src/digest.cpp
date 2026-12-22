#include <hotlap/digest.hpp>

#include <openssl/rand.h>
#include <array>
#include <span>
#include <stdexcept>

namespace hotlap {
namespace {
std::string hex(std::span<const unsigned char> bytes) {
    constexpr std::string_view digits = "0123456789abcdef";
    std::string out;
    out.reserve(bytes.size() * 2);
    for (const auto b : bytes) {
        out.push_back(digits[b >> 4]);
        out.push_back(digits[b & 15]);
    }
    return out;
}

template<std::size_t N>
std::string secure_random() {
    std::array<unsigned char, N> bytes;
    if (RAND_bytes(bytes.data(), static_cast<int>(bytes.size())) != 1)
        throw std::runtime_error("System randomness is unavailable");
    return hex(bytes);
}
}

Digest::Digest() : context_(EVP_MD_CTX_new(), EVP_MD_CTX_free) {
    if (!context_ || EVP_DigestInit_ex(context_.get(), EVP_sha256(), nullptr) != 1)
        throw std::runtime_error("Cannot initialize SHA-256");
}

void Digest::add(std::string_view bytes) {
    if (EVP_DigestUpdate(context_.get(), bytes.data(), bytes.size()) != 1)
        throw std::runtime_error("Cannot update SHA-256");
}

std::string Digest::finish() {
    std::array<unsigned char, EVP_MAX_MD_SIZE> bytes;
    unsigned int length = 0;
    if (EVP_DigestFinal_ex(context_.get(), bytes.data(), &length) != 1)
        throw std::runtime_error("Cannot finish SHA-256");
    return hex(std::span(bytes).first(length));
}

std::string sha256(std::string_view input) {
    Digest digest;
    digest.add(input);
    return digest.finish();
}

std::string random_id() { return secure_random<16>(); }
std::string random_token() { return secure_random<32>(); }
}
