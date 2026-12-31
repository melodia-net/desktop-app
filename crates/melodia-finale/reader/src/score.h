#pragma once

#include <string>
#include <vector>

#include "json.h"
#include "musx/dom/Document.h"

namespace melodia {

struct Message
{
    std::string level;
    std::string text;
};

// Writes everything Melodia uses from a Finale document. The Rust side of this
// format is ../../src/exchange.rs; change both together.
void writeScore(Json& json, const musx::dom::DocumentPtr& document, std::vector<Message>& messages);

} // namespace melodia
