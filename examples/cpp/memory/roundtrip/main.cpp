#include <fury/codec.hpp>
#include <iostream>

struct User {
    std::int64_t id;
    std::string display_name;
    FURY_MODEL(User, FURY_FIELD(User, id), FURY_FIELD(User, display_name));
    bool operator==(const User&) const = default;
};

int main() {
    fury::Codec<User> codec;
    const std::vector<User> users{{9'007'199'254'740'993, "Ada"}, {9'007'199'254'740'994, "Лин"}};
    const auto page = codec.encode_page(users);
    if (codec.decode_page(page, 2) != users) return 1;
    std::cout << page.size() << " bytes\n";
    for (const auto& user : users) std::cout << user.id << ' ' << user.display_name << '\n';
}
