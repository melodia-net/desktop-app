// Writes JSON straight to a string, in order.
#pragma once

#include <cmath>
#include <concepts>
#include <cstdint>
#include <cstdio>
#include <string>
#include <string_view>

namespace melodia {

class Json
{
public:
    [[nodiscard]] const std::string& text() const { return m_text; }

    void open(char bracket)
    {
        separate();
        m_text += bracket;
        m_first = true;
    }
    void close(char bracket)
    {
        m_text += bracket;
        m_first = false;
    }
    void key(std::string_view name)
    {
        separate();
        quote(name);
        m_text += ':';
        m_first = true; // The value needs no comma.
    }

    void value(std::string_view text)
    {
        separate();
        quote(text);
    }
    void value(const char* text) { value(std::string_view(text)); }
    void value(bool flag)
    {
        separate();
        m_text += flag ? "true" : "false";
    }
    template <std::integral T>
        requires(!std::same_as<T, bool>)
    void value(T number)
    {
        separate();
        m_text += std::to_string(number);
    }
    void value(double number)
    {
        separate();
        char buffer[32];
        std::snprintf(buffer, sizeof buffer, "%.6g", std::isfinite(number) ? number : 0.0);
        m_text += buffer;
    }

    template <typename T>
    void field(std::string_view name, const T& content)
    {
        key(name);
        value(content);
    }
    // Leaves the field out when it holds nothing: most of a score is defaults.
    template <typename T>
    void optional(std::string_view name, const T& content)
    {
        if (content != T{}) {
            field(name, content);
        }
    }

    // Goes back to an earlier point, when part of the score turns out unreadable.
    struct Mark
    {
        std::size_t size;
        bool first;
    };
    [[nodiscard]] Mark mark() const { return {m_text.size(), m_first}; }
    void rewind(Mark mark)
    {
        m_text.resize(mark.size);
        m_first = mark.first;
    }

private:
    void separate()
    {
        if (!m_first) {
            m_text += ',';
        }
        m_first = false;
    }

    // Finale's text can hold bytes that are not UTF-8, which JSON does not allow.
    static std::size_t validLength(std::string_view text)
    {
        const auto byte = [&](std::size_t i) { return i < text.size() ? static_cast<unsigned char>(text[i]) : 0U; };
        const auto follows = [&](std::size_t i) { return (byte(i) & 0xC0U) == 0x80U; };
        const unsigned lead = byte(0);
        if (lead < 0x80U) return 1;
        if (lead >= 0xC2U && lead <= 0xDFU) return follows(1) ? 2 : 0;
        if (lead >= 0xE0U && lead <= 0xEFU) {
            const bool overlong = lead == 0xE0U && byte(1) < 0xA0U;
            const bool surrogate = lead == 0xEDU && byte(1) > 0x9FU;
            return follows(1) && follows(2) && !overlong && !surrogate ? 3 : 0;
        }
        if (lead >= 0xF0U && lead <= 0xF4U) {
            const bool overlong = lead == 0xF0U && byte(1) < 0x90U;
            const bool tooHigh = lead == 0xF4U && byte(1) > 0x8FU;
            return follows(1) && follows(2) && follows(3) && !overlong && !tooHigh ? 4 : 0;
        }
        return 0;
    }

    void quote(std::string_view text)
    {
        m_text += '"';
        while (!text.empty()) {
            const std::size_t length = validLength(text);
            const char c = text.front();
            if (length == 0) {
                m_text += "\\ufffd";
                text.remove_prefix(1);
                continue;
            }
            if (c == '"' || c == '\\') {
                m_text += '\\';
                m_text += c;
            } else if (static_cast<unsigned char>(c) < 0x20) {
                char buffer[8];
                std::snprintf(buffer, sizeof buffer, "\\u%04x", static_cast<unsigned>(c));
                m_text += buffer;
            } else {
                m_text += text.substr(0, length);
            }
            text.remove_prefix(length);
        }
        m_text += '"';
    }

    std::string m_text;
    bool m_first = true;
};

} // namespace melodia
