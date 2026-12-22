#pragma once
#include <openssl/evp.h>
#include <memory>
#include <string>
#include <string_view>

namespace hotlap {
class Digest {
public:
    Digest();
    void add(std::string_view bytes);
    std::string finish();
private:
    std::unique_ptr<EVP_MD_CTX, decltype(&EVP_MD_CTX_free)> context_;
};
std::string sha256(std::string_view input);
std::string random_id();
std::string random_token();
}
