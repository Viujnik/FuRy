#include <fury/codec.hpp>
#include <array>
#include <iostream>
#include <limits>

struct ExchangeLap {
    std::int64_t id;
    std::string pilot;
    std::optional<std::string> note;
    FURY_MODEL(ExchangeLap, FURY_FIELD(ExchangeLap, id), FURY_FIELD(ExchangeLap, pilot),
               FURY_FIELD(ExchangeLap, note));
};

int main() {
    try {
        constexpr std::size_t max_input = 65536;
        std::array<char, max_input + 1> raw{};
        std::cin.read(raw.data(), raw.size());
        const auto size = static_cast<std::size_t>(std::cin.gcount());
        if (std::cin.bad() || size > max_input) return 2;
        const auto* begin = reinterpret_cast<const std::uint8_t*>(raw.data());
        fury::Codec<ExchangeLap> codec;
        auto lap = codec.decode({begin, size});
        if (lap.id == std::numeric_limits<std::int64_t>::max()) return 2;
        ++lap.id;
        lap.pilot += " → C++";
        const auto output = codec.encode(lap);
        std::cout.write(reinterpret_cast<const char*>(output.data()), output.size());
        return std::cout ? 0 : 1;
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 2;
    }
}
