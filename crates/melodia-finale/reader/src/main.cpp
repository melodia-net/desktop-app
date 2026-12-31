// Reads one Finale score from standard input and writes it as JSON to standard
// output. It opens no files and no connections.
//
//   melodia-finale-reader mus         a .mus file, exactly as saved
//   melodia-finale-reader enigmaxml   the EnigmaXML from inside a .musx file
//
// Exit codes: 0 read, 1 could not be read (the reason is on standard error),
// 2 started wrongly.

#include <cstdio>
#include <exception>
#include <iostream>
#include <iterator>
#include <span>
#include <string>
#include <string_view>
#include <vector>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

#include "finale_mus_reader/reader.h"
#include "json.h"
#include "limits.h"
#include "musx/musx.h"
#include "score.h"

namespace {

using Xml = musx::xml::pugi::Document;

std::vector<char> readInput()
{
    std::vector<char> bytes;
    char buffer[1 << 16];
    while (const std::size_t count = std::fread(buffer, 1, sizeof buffer, stdin)) {
        bytes.insert(bytes.end(), buffer, buffer + count);
    }
    return bytes;
}

std::string_view levelName(musx::util::Logger::LogLevel level)
{
    using enum musx::util::Logger::LogLevel;
    switch (level) {
    case Error: return "error";
    case Warning: return "warning";
    default: return "info";
    }
}

} // namespace

int main(int argc, char** argv)
{
    const std::string_view kind = argc == 2 ? argv[1] : "";
    if (kind != "mus" && kind != "enigmaxml") {
        std::cerr << "usage: melodia-finale-reader mus|enigmaxml < file\n";
        return 2;
    }
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
#endif
    melodia::limitMemory();

    std::vector<melodia::Message> messages;
    musx::util::Logger::setCallback([&](auto level, const std::string& text) {
        if (level == musx::util::Logger::LogLevel::Error || level == musx::util::Logger::LogLevel::Warning) {
            messages.push_back({std::string(levelName(level)), text});
        }
    });

    try {
        const auto bytes = readInput();
        musx::dom::DocumentPtr document;
        if (kind == "mus") {
            const std::span data(reinterpret_cast<const std::uint8_t*>(bytes.data()), bytes.size());
            document = finale_mus_reader::Reader::create<Xml>({}).read(data, {});
        } else {
            document = musx::factory::DocumentFactory::create<Xml>(bytes);
        }
        if (!document) {
            throw std::runtime_error("this is not a Finale score");
        }
        melodia::Json json;
        melodia::writeScore(json, document, messages);
        const auto& text = json.text();
        if (std::fwrite(text.data(), 1, text.size(), stdout) != text.size() || std::fflush(stdout) != 0) {
            std::cerr << "could not write the result\n";
            return 1;
        }
        return 0;
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
