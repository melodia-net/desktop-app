#pragma once

namespace melodia {

// Caps the memory this process may use, so that a damaged file cannot take the
// computer with it. Melodia limits the time from outside.
void limitMemory();

} // namespace melodia
