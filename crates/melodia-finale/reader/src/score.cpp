#include "score.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <functional>
#include <set>
#include <span>

#include "musx/musx.h"
#include "smufl_mapping.h"

namespace melodia {
namespace {

using namespace musx::dom;
using musx::util::EnigmaParsingContext;
using musx::util::EnigmaString;
using musx::util::EnigmaStyles;
using musx::util::Fraction;

constexpr int FORMAT = 1;

class Writer
{
public:
    Writer(Json& json, const DocumentPtr& document, std::vector<Message>& messages)
        : m_json(json), m_doc(document), m_messages(messages)
    {}

    void write()
    {
        object([&] {
            m_json.field("format", FORMAT);
            m_json.key("source");
            object([&] { source(); });
            m_json.key("info");
            object([&] { info(); });
            m_json.key("options");
            object([&] { options(); });
            list("clefs", [&] { clefs(); });
            list("staves", [&] { staves(); });
            list("instruments", [&] { instruments(); });
            list("staff_styles", [&] { staffStyles(); });
            list("groups", [&] { groups(); });
            list("measures", [&] { measures(); });
            list("cells", [&] { cells(); });
            list("articulations", [&] { articulations(); });
            list("expressions", [&] { expressions(); });
            list("shapes", [&] { shapes(); });
            list("chords", [&] { chords(); });
            list("measure_texts", [&] { measureTexts(); });
            list("number_regions", [&] { numberRegions(); });
            list("parts", [&] { parts(); });
            m_json.key("left_out");
            object([&] { leftOut(); });
            // Last, because reading the rest adds to it.
            list("messages", [&] { messages(); });
        });
    }

private:
    // --- Helpers ---------------------------------------------------------

    template <typename F>
    void object(F&& body)
    {
        m_json.open('{');
        body();
        m_json.close('}');
    }
    template <typename F>
    void list(std::string_view name, F&& body)
    {
        m_json.key(name);
        m_json.open('[');
        body();
        m_json.close(']');
    }
    void pair(std::string_view name, int first, int second)
    {
        list(name, [&] {
            m_json.value(first);
            m_json.value(second);
        });
    }
    void time(std::string_view name, const Fraction& fraction) { pair(name, fraction.numerator(), fraction.denominator()); }
    void time(std::string_view name, Edu edu) { time(name, Fraction::fromEdu(edu)); }

    void warn(std::string text) { m_messages.push_back({"warning", std::move(text)}); }

    // Writes one item. When the item is damaged it is left out and reported,
    // so that one bad item does not cost the person the whole score.
    template <typename F>
    void item(const std::string& what, F&& body)
    {
        const auto mark = m_json.mark();
        try {
            object(body);
        } catch (const std::bad_alloc&) {
            throw;
        } catch (const std::exception& error) {
            m_json.rewind(mark);
            warn(what + " could not be read: " + error.what());
        }
    }

    // The SMuFL name of a music symbol, or nothing for ordinary text.
    static std::string glyph(const FontInfo& font, char32_t character)
    {
        const auto name = font.getName();
        const auto* found = smufl_mapping::getGlyphNameForFont(
            name, font.calcDrawnCharacter(character), font.calcIsSMuFL() || isKnownSmufl(name), smufl_mapping::SmuflGlyphSource::Finale);
        return found ? std::string(*found) : std::string{};
    }
    // musxdom looks for a font's files on this computer. The name is enough.
    static bool isKnownSmufl(const std::string& name) { return smufl_mapping::getSmuflFontInfo(name).has_value(); }

    void symbol(std::string_view name, const FontInfo& font, char32_t character)
    {
        if (!character) {
            return;
        }
        m_json.key(name);
        object([&] {
            m_json.field("char", static_cast<std::uint32_t>(character));
            m_json.field("font", font.getName());
            m_json.field("size", font.fontSize);
            const auto name = glyph(font, character);
            m_json.optional("glyph", name);
            m_json.optional("code", standardCode(name));
        });
    }

    // Text as a list of runs, each in one font.
    void runs(std::string_view name, const EnigmaParsingContext& context)
    {
        if (!context) {
            return;
        }
        list(name, [&] {
            context.parseEnigmaText([&](const std::string& text, const EnigmaStyles& styles) {
                if (text.empty()) {
                    return true;
                }
                object([&] {
                    m_json.field("text", text);
                    const auto& font = *styles.font;
                    std::string fontName;
                    try {
                        fontName = font.getName();
                    } catch (const std::exception&) {
                        // Some files name a font that they do not define.
                    }
                    m_json.field("font", fontName);
                    m_json.field("size", font.fontSize);
                    m_json.optional("bold", font.bold);
                    m_json.optional("italic", font.italic);
                    m_json.optional("underline", font.underline);
                    m_json.optional("absolute", font.absolute);
                    m_json.optional("hidden", font.hidden);
                    m_json.optional("raise", styles.baseline + styles.superscript);
                    m_json.optional("tracking", styles.tracking);
                    if (!fontName.empty()) {
                        symbolNames(font, text);
                    }
                });
                return true;
            }, automaticValue, EnigmaString::EnigmaParsingOptions(EnigmaString::AccidentalStyle::Unicode));
        });
    }

    // Values that change from page to page stay as a name between \x01 and \x02.
    // musxdom fills in the rest, such as the sharp in "Clarinet in F#".
    static std::optional<std::string> automaticValue(const std::vector<std::string>& command)
    {
        static const std::set<std::string, std::less<>> kept{
            "page", "totpages", "title", "subtitle", "composer", "arranger", "lyricist", "copyright", "partname", "filename", "date", "fdate", "time"};
        if (command.empty()) {
            return std::nullopt;
        }
        std::string name = command.front();
        if (!name.empty() && name.front() == '^') {
            name.erase(0, 1);
        }
        if (name == "cprsym") {
            return "\u00A9"; // musxdom writes "@"
        }
        if (!kept.contains(name)) {
            return std::nullopt;
        }
        const auto shift = name == "page" && command.size() > 1 ? ":" + command[1] : std::string{};
        return "\x01" + name + shift + "\x02";
    }

    // The code of a symbol that every SMuFL font has, or 0.
    static std::uint32_t standardCode(const std::string& name)
    {
        const auto* info = smufl_mapping::getGlyphInfo(name, smufl_mapping::SmuflGlyphSource::Smufl);
        return info ? static_cast<std::uint32_t>(info->codepoint) : 0;
    }

    // For a run in a music font, the SMuFL name and code of each of its characters.
    void symbolNames(const FontInfo& font, const std::string& text)
    {
        const auto fontName = font.getName();
        if (!isKnownSmufl(fontName) && !smufl_mapping::getLegacyFontInfo(fontName)) {
            return;
        }
        list("glyphs", [&] {
            for (std::size_t i = 0; i < text.size();) {
                const auto lead = static_cast<unsigned char>(text[i]);
                const std::size_t length = lead < 0x80 ? 1 : lead < 0xE0 ? 2 : lead < 0xF0 ? 3 : 4;
                char32_t code = length == 1 ? lead : lead & (0x7FU >> length);
                for (std::size_t k = 1; k < length && i + k < text.size(); ++k) {
                    code = (code << 6U) | (static_cast<unsigned char>(text[i + k]) & 0x3FU);
                }
                const auto name = glyph(font, code);
                m_json.open('[');
                m_json.value(name);
                m_json.value(standardCode(name));
                m_json.close(']');
                i += length;
            }
        });
    }

    static std::string_view barline(others::Measure::BarlineType type)
    {
        using enum others::Measure::BarlineType;
        switch (type) {
        case None: return "none";
        case OptionsDefault: return "default";
        case Normal: return "normal";
        case Double: return "double";
        case Final: return "final";
        case Solid: return "thick";
        case Dashed: return "dashed";
        case Tick: return "tick";
        case Custom: return "custom";
        }
        return "normal";
    }

    void pitch(std::string_view name, const Note::NoteProperties& note)
    {
        list(name, [&] {
            m_json.value(static_cast<int>(note.noteName));
            m_json.value(note.octave);
            m_json.value(note.alteration);
        });
    }

    void keySignature(const KeySignature& key)
    {
        m_json.key("key");
        object([&] {
            m_json.optional("none", key.keyless);
            m_json.optional("accidentals_on_notes", key.hideKeySigShowAccis);
            if (key.isLinear()) {
                m_json.field("fifths", key.getAlteration(KeySignature::KeyContext::Concert));
                m_json.optional("mode", key.getKeyMode());
            } else {
                m_json.field("custom", static_cast<int>(key.key));
            }
        });
    }

    void timeSignature(std::string_view name, const TimeSignature& signature)
    {
        m_json.key(name);
        object([&] {
            if (signature.getAbbreviatedSymbol()) {
                m_json.field("symbol", signature.isCutTime() ? "cut" : "common");
            }
            list("parts", [&] {
                for (const auto& component : signature.components) {
                    object([&] {
                        list("beats", [&] {
                            for (const auto& count : component.counts) {
                                m_json.open('[');
                                m_json.value(count.numerator());
                                m_json.value(count.denominator());
                                m_json.close(']');
                            }
                        });
                        list("units", [&] {
                            for (const auto unit : component.units) {
                                m_json.value(unit);
                            }
                        });
                    });
                }
            });
        });
    }

    // --- The document ----------------------------------------------------

    void source()
    {
        const auto& header = m_doc->getHeader();
        if (!header) {
            return;
        }
        const auto file = [&](std::string_view name, const header::FileInfo& info) {
            m_json.key(name);
            object([&] {
                pair("version", info.finaleVersion.major, info.finaleVersion.minor);
                m_json.field("year", info.year);
                m_json.field("platform",
                    info.platform == header::Platform::Mac ? "mac" : info.platform == header::Platform::Windows ? "windows" : "other");
            });
        };
        file("created", header->created);
        file("modified", header->modified);
    }

    void info()
    {
        using enum texts::FileInfoText::TextType;
        const auto text = [&](std::string_view name, texts::FileInfoText::TextType type) {
            if (const auto found = m_doc->getTexts()->get<texts::FileInfoText>(static_cast<Cmper>(type))) {
                m_json.optional(name, EnigmaString::trimTags(found->text));
            }
        };
        text("title", Title);
        text("subtitle", Subtitle);
        text("composer", Composer);
        text("arranger", Arranger);
        text("lyricist", Lyricist);
        text("copyright", Copyright);
        text("description", Description);
    }

    void options()
    {
        if (const auto fonts = m_doc->getOptions()->get<options::FontOptions>()) {
            const auto font = fonts->getFontInfo(options::FontOptions::FontType::Music);
            m_json.field("music_font", font->getName());
            m_json.field("music_font_size", font->fontSize);
        }
        if (const auto globals = m_doc->getOthers()->get<others::PartGlobals>(SCORE_PARTID, MUSX_GLOBALS_CMPER)) {
            m_json.optional("written_pitch", globals->showTransposed);
        }
        if (const auto page = m_doc->getOptions()->get<options::PageFormatOptions>()) {
            m_json.optional("facing_pages", page->pageFormatScore && page->pageFormatScore->facingPages);
        }
        m_json.key("lines");
        object([&] { lines(); });
        m_json.key("texts");
        object([&] { textLooks(); });
    }

    // How often the file has something that nothing else here mentions.
    //
    // The adjustments are counted and not sent, because they correct the place
    // that Finale gives something at first. On Finale's own pages, beams with such
    // a correction end up where Melodia puts them without it.
    void leftOut()
    {
        const auto& others = m_doc->getOthers();
        const auto& details = m_doc->getDetails();
        const auto moved = [](const auto&... distances) { return ((distances != 0) || ...); };

        std::size_t adjusted = 0;
        for (const auto& change : details->getArray<details::AccidentalAlterations>(SCORE_PARTID)) {
            adjusted += moved(change->hOffset, change->allowVertPos ? change->vOffset : 0, change->percent ? change->percent - 100 : 0) ? 1 : 0;
        }
        for (const auto& change : details->getArray<details::DotAlterations>(SCORE_PARTID)) {
            adjusted += moved(change->hOffset, change->vOffset, change->interdotSpacing) ? 1 : 0;
        }
        for (const auto& change : details->getArray<details::StemAlterations>(SCORE_PARTID)) {
            adjusted += moved(change->upVertAdjust, change->downVertAdjust, change->upHorzAdjust, change->downHorzAdjust) ? 1 : 0;
        }
        const auto ties = [&]<typename Tie>() {
            for (const auto& tie : details->getArray<Tie>(SCORE_PARTID)) {
                adjusted += tie->stPtAdjOn || tie->enPtAdjOn || tie->ctlPtAdjOn ? 1 : 0;
            }
        };
        ties.template operator()<details::TieAlterStart>();
        ties.template operator()<details::TieAlterEnd>();
        const auto beams = [&]<typename Beam>() {
            for (const auto& beam : details->getArray<Beam>(SCORE_PARTID)) {
                adjusted += beam->isActive() && moved(beam->leftOffsetY, beam->rightOffsetY) ? 1 : 0;
            }
        };
        beams.template operator()<details::BeamAlterationsUpStem>();
        beams.template operator()<details::BeamAlterationsDownStem>();
        adjusted += details->getArray<details::BeamExtensionUpStem>(SCORE_PARTID).size();
        adjusted += details->getArray<details::BeamExtensionDownStem>(SCORE_PARTID).size();
        m_json.optional("adjustments", adjusted);
        m_json.optional("pictures",
            others->getArray<others::PageGraphicAssign>(SCORE_PARTID).size() + details->getArray<details::MeasureGraphicAssign>(SCORE_PARTID).size());
        m_json.optional("ossias",
            others->getArray<others::PageOssiaAssign>(SCORE_PARTID).size() + details->getArray<details::MeasureOssiaAssign>(SCORE_PARTID).size());
    }

    template <typename Options>
    [[nodiscard]] auto option() const
    {
        return m_doc->getOptions()->get<Options>();
    }

    // The document's thicknesses and distances, in 1/64 EVPU. Zero is left out,
    // which is also what an old file has where it does not say.
    void lines()
    {
        const auto evpu = [&](std::string_view name, double distance) { m_json.optional(name, std::llround(distance * 64)); };
        const auto efix = [&](std::string_view name, Efix distance) { m_json.optional(name, static_cast<long long>(distance)); };
        if (const auto curves = option<options::LineCurveOptions>()) {
            efix("staff_line", curves->staffLineWidth);
            efix("ledger_line", curves->legerLineWidth);
            evpu("ledger_extension", (curves->legerFrontLength + curves->legerBackLength) / 2.0);
        }
        if (const auto stems = option<options::StemOptions>()) {
            efix("stem", stems->stemWidth);
            evpu("stem_length", stems->stemLength);
        }
        if (const auto beams = option<options::BeamOptions>()) {
            efix("beam", beams->beamWidth);
            evpu("beam_step", beams->beamSepar);
            evpu("beam_max_rise", beams->maxSlope);
        }
        if (const auto barlines = option<options::BarlineOptions>()) {
            efix("thin_barline", barlines->barlineWidth);
            efix("thick_barline", barlines->thickBarlineWidth);
            efix("barline_gap", barlines->doubleBarlineSpace);
        }
        if (const auto repeats = option<options::RepeatOptions>()) {
            evpu("repeat_dot_gap", repeats->backwardDotHPos);
            efix("ending_line", repeats->bracketLineWidth);
        }
        if (const auto shapes = option<options::SmartShapeOptions>()) {
            evpu("slur_edges", (shapes->slurThicknessCp1Y + shapes->slurThicknessCp2Y) / 2.0);
            evpu("slur_end", shapes->smartSlurTipWidth);
            efix("hairpin", shapes->crescLineWidth);
            evpu("hairpin_opening", shapes->crescHeight);
            efix("shape_line", shapes->smartLineWidth);
        }
        if (const auto ties = option<options::TieOptions>()) {
            evpu("tie_edges", (ties->thicknessLeft + ties->thicknessRight) / 2.0);
            evpu("tie_end", ties->tieTipWidth);
        }
        if (const auto tuplets = option<options::TupletOptions>()) {
            efix("tuplet_bracket", tuplets->tupLineWidth);
        }
        if (const auto accidentals = option<options::AccidentalOptions>()) {
            evpu("accidental_gap", accidentals->acciNoteSpace);
        }
        if (const auto dots = option<options::AugmentationDotOptions>()) {
            evpu("dot_gap", dots->dotNoteOffset);
        }
        if (const auto spacing = option<options::MusicSpacingOptions>()) {
            evpu("note_gap", spacing->minDistance);
            evpu("after_barline", spacing->musFront);
            evpu("before_barline", spacing->musBack);
            m_json.optional("reference_edu", spacing->referenceDuration);
            evpu("reference_width", spacing->referenceWidth);
            m_json.optional("spacing_percent", std::llround(spacing->scalingFactor * 100));
        }
        if (const auto graces = option<options::GraceNoteOptions>()) {
            m_json.optional("grace_percent", graces->gracePerc);
        }
        if (const auto clefs = option<options::ClefOptions>()) {
            m_json.optional("small_clef_percent", clefs->clefChangePercent);
        }
    }

    void look(std::string_view name, const FontInfo& font)
    {
        std::string family;
        try {
            family = font.getName();
        } catch (const std::exception&) {
            return; // Some files name a font that they do not define.
        }
        if (isKnownSmufl(family) || smufl_mapping::getLegacyFontInfo(family)) {
            return; // A music font says nothing about words.
        }
        m_json.key(name);
        object([&] {
            m_json.field("font", family);
            m_json.field("size", font.fontSize);
            m_json.optional("bold", font.bold);
            m_json.optional("italic", font.italic);
            m_json.optional("absolute", font.absolute);
        });
    }

    // How words look where a text does not say it itself.
    void textLooks()
    {
        if (const auto fonts = option<options::FontOptions>()) {
            using enum options::FontOptions::FontType;
            const auto usual = [&](std::string_view name, options::FontOptions::FontType type) {
                if (const auto font = fonts->getFontInfoOrNull(type)) {
                    look(name, *font);
                }
            };
            usual("chord", Chord);
            usual("ending", Ending);
            usual("repeat", Repeat);
            usual("staff_name", StaffNames);
            if (!lyricLook<texts::LyricsVerse>() && !lyricLook<texts::LyricsChorus>() && !lyricLook<texts::LyricsSection>()) {
                usual("lyric", LyricVerse);
            }
        }
        for (const auto& category : m_doc->getOthers()->getArray<others::MarkingCategory>(SCORE_PARTID)) {
            using enum others::MarkingCategory::CategoryType;
            if (category->userCreated || !category->textFont) {
                continue;
            }
            switch (category->categoryType) {
            case TempoMarks: look("tempo", *category->textFont); break;
            case ExpressiveText: look("expressive", *category->textFont); break;
            case TechniqueText: look("technique", *category->textFont); break;
            case RehearsalMarks: look("rehearsal", *category->textFont); break;
            default: break;
            }
        }
    }

    // The font of the first words that are sung. Lyrics carry their own fonts,
    // so the document's usual one can be another.
    template <typename Lyrics>
    bool lyricLook()
    {
        for (const auto& lyrics : m_doc->getTexts()->getArray<Lyrics>()) {
            bool found = false;
            for (std::size_t i = 0; i < lyrics->syllables.size() && !found; ++i) {
                lyrics->iterateStylesForSyllable(i, [&](const std::string& text, const EnigmaStyles& styles) {
                    found = text.find_first_not_of(" \r\n\t") != std::string::npos;
                    if (found) {
                        look("lyric", *styles.font);
                    }
                    return !found;
                });
            }
            if (found) {
                return true;
            }
        }
        return false;
    }

    void clefs()
    {
        const auto options = m_doc->getOptions()->get<options::ClefOptions>();
        if (!options) {
            return;
        }
        for (std::size_t i = 0; i < options->clefDefs.size(); ++i) {
            const auto& def = options->clefDefs[i];
            object([&] {
                const auto [type, octave] = def->calcInfo();
                using enum music_theory::ClefType;
                const std::string_view name = [&, type = type]() -> std::string_view {
                    switch (type) {
                    case G: return "g";
                    case C: return "c";
                    case F: return "f";
                    case Percussion1:
                    case Percussion2: return "percussion";
                    case Tab:
                    case TabSerif: return "tab";
                    default: return "unknown";
                    }
                }();
                m_json.field("kind", name);
                m_json.optional("octave", octave);
                // The tablature clefs of settings.cpp have no drawing, but are not blank.
                const bool ownTablature = name == "tab" && def->isShape && !def->shapeId;
                m_json.optional("blank", def->isBlank() && !ownTablature);
                // Both count half spaces from the top line, downwards being negative.
                m_json.field("middle_c", def->middleCPos);
                m_json.field("position", def->staffPosition);
            });
        }
    }

    // --- Staves ----------------------------------------------------------

    void names(const others::Staff& staff)
    {
        const auto full = staff.getFullInstrumentNameCtx(SCORE_PARTID, true);
        const auto abbreviated = staff.getAbbreviatedInstrumentNameCtx(SCORE_PARTID, true);
        runs("name", full);
        m_json.optional("name_number", full.affixText);
        m_json.optional("name_number_first", !full.affixText.empty() && full.affixIsPrefix);
        runs("short_name", abbreviated);
    }

    void staffLook(const others::Staff& staff, bool withAll, const others::StaffStyle::Masks* masks)
    {
        const auto wants = [&](bool others::StaffStyle::Masks::*mask) { return withAll || masks->*mask; };
        using Masks = others::StaffStyle::Masks;
        if (wants(&Masks::staffType)) {
            if (staff.staffLines) {
                m_json.field("lines", *staff.staffLines);
            } else if (staff.customStaff) {
                list("line_positions", [&] {
                    for (const int line : *staff.customStaff) {
                        m_json.value(line);
                    }
                });
            }
            m_json.field("line_space", staff.lineSpace);
        }
        if (wants(&Masks::defaultClef)) {
            m_json.field("clef", staff.defaultClef);
        }
        if (wants(&Masks::transposition) && staff.transposition) {
            m_json.key("transposition");
            object([&] {
                const auto [diatonic, alteration] = staff.calcTranspositionInterval();
                m_json.field("steps", diatonic);
                m_json.field("alteration", alteration);
                if (staff.transposition->keysig) {
                    m_json.field("key_fifths", staff.transposition->keysig->adjust);
                }
                if (staff.transposition->setToClef) {
                    m_json.field("clef", staff.transposedClef);
                }
            });
        }
        if (wants(&Masks::notationStyle)) {
            using enum others::Staff::NotationStyle;
            m_json.field("notation",
                staff.notationStyle == Percussion ? "percussion" : staff.notationStyle == Tablature ? "tablature" : "standard");
        }
        if (wants(&Masks::altNotation)) {
            using enum others::Staff::AlternateNotation;
            const std::string_view name = [&]() -> std::string_view {
                switch (staff.altNotation) {
                case SlashBeats: return "slashes";
                case Rhythmic: return "rhythmic";
                case OneBarRepeat: return "one_bar_repeat";
                case TwoBarRepeat: return "two_bar_repeat";
                case BlankWithRests: return "blank_with_rests";
                case Blank: return "blank";
                default: return "normal";
                }
            }();
            m_json.field("alternate", name);
            if (staff.altNotation != Normal) {
                m_json.field("alternate_layer", staff.altLayer + 1);
            }
        }
        const auto flag = [&](std::string_view name, bool Masks::*mask, bool value) {
            if (withAll) {
                m_json.optional(name, value);
            } else if (masks->*mask) {
                m_json.field(name, value);
            }
        };
        flag("hidden", &Masks::hideStaff, staff.calcVisibility() != StaffVisibility::Show);
        flag("cutaway", &Masks::hideStaff, staff.calcVisibility() == StaffVisibility::Cutaway);
        flag("hide_lines", &Masks::hideStaffLines, staff.hideStaffLines);
        flag("hide_barlines", &Masks::hideBarlines, staff.hideBarlines);
        flag("hide_clefs", &Masks::negClef, staff.hideClefs);
        flag("hide_keys", &Masks::negKey, staff.hideKeySigs);
        flag("hide_times", &Masks::negTime, staff.hideTimeSigs);
        flag("hide_rests", &Masks::showRests, staff.hideRests);
        flag("hide_stems", &Masks::showStems, staff.hideStems);
        flag("hide_ties", &Masks::showTies, staff.hideTies);
        flag("hide_dots", &Masks::showDots, staff.hideDots);
        flag("hide_lyrics", &Masks::hideLyrics, staff.hideLyrics);
        flag("hide_chords", &Masks::hideChords, staff.hideChords);
        flag("hide_measure_numbers", &Masks::negMnumb, staff.hideMeasNums);
        flag("hide_repeats", &Masks::negRepeat, staff.hideRepeats);
        flag("blank_measures", &Masks::blankMeasureRest, staff.blankMeasure);
        flag("flat_beams", &Masks::flatBeams, staff.flatBeams);
    }

    void staves()
    {
        for (const auto& used : m_doc->calcUniqueScrollViewStaves(SCORE_PARTID)) {
            const auto staff = m_doc->getOthers()->get<others::Staff>(SCORE_PARTID, used->staffId);
            if (!staff) {
                warn("Staff " + std::to_string(used->staffId) + " is listed in the score but missing from the file.");
                continue;
            }
            item("Staff " + std::to_string(used->staffId), [&] {
                m_json.field("id", used->staffId);
                m_json.field("distance", used->distFromTop);
                names(*staff);
                m_json.optional("hide_name", !staff->calcShowInstrumentName());
                m_json.optional("instrument", staff->instUuid);
                m_json.optional("own_keys", staff->floatKeys);
                m_json.optional("own_times", staff->floatTime);
                staffLook(*staff, true, nullptr);
                using enum StemDirection;
                if (staff->stemDirection != Default) {
                    m_json.field("stems", staff->stemDirection == AlwaysUp ? "up" : "down");
                }
            });
            m_staves.push_back(used->staffId);
        }
    }

    // The staves of each instrument, from top to bottom.
    void instruments()
    {
        std::set<StaffCmper> done;
        for (const auto staffId : m_staves) {
            if (done.contains(staffId)) {
                continue;
            }
            std::vector<StaffCmper> together{staffId};
            if (const auto* found = m_doc->getInstruments().getInstrumentForStaff(staffId)) {
                together = found->getSequentialStaves();
            }
            m_json.open('[');
            for (const auto one : together) {
                if (std::ranges::find(m_staves, one) != m_staves.end() && done.insert(one).second) {
                    m_json.value(one);
                }
            }
            m_json.close(']');
        }
    }

    void staffStyles()
    {
        for (const auto staffId : m_staves) {
            for (const auto& assign : m_doc->getOthers()->getArray<others::StaffStyleAssign>(SCORE_PARTID, staffId)) {
                const auto style = assign->getStaffStyle();
                if (!style || !style->masks) {
                    continue;
                }
                item("A staff style on staff " + std::to_string(staffId), [&] {
                    m_json.field("staff", staffId);
                    m_json.field("name", style->styleName);
                    range(*assign);
                    if (style->masks->fullName) {
                        runs("staff_name", style->getFullInstrumentNameCtx(SCORE_PARTID, true));
                    }
                    if (style->masks->abrvName) {
                        runs("staff_short_name", style->getAbbreviatedInstrumentNameCtx(SCORE_PARTID, true));
                    }
                    if (style->containsInstrumentChange()) {
                        m_json.field("instrument", style->instUuid);
                    }
                    staffLook(*style, false, style->masks.get());
                });
            }
        }
    }

    // The end is the start of the last entry covered, or null for "to the end of the measure".
    void range(const others::EnigmaMusicRange& range)
    {
        m_json.field("from_measure", range.startMeas);
        time("from", range.startEdu);
        const auto last = m_doc->getOthers()->getArray<others::Measure>(SCORE_PARTID).size();
        m_json.field("to_measure", std::min<int>(range.endMeas, static_cast<int>(last)));
        const auto measure = m_doc->getOthers()->get<others::Measure>(SCORE_PARTID, static_cast<Cmper>(range.endMeas));
        if (measure && Fraction::fromEdu(range.endEdu) < measure->calcDuration()) {
            time("to", range.endEdu);
        }
    }

    void groups()
    {
        for (const auto& group : m_doc->getDetails()->getArray<details::StaffGroup>(SCORE_PARTID, m_doc->calcScrollViewCmper(SCORE_PARTID))) {
            item("A staff group", [&] {
                m_json.field("from_staff", group->startInst);
                m_json.field("to_staff", group->endInst);
                if (!group->isAllMeasures()) {
                    m_json.field("from_measure", group->startMeas);
                    m_json.field("to_measure", group->endMeas);
                }
                if (!group->hideName) {
                    runs("name", group->getFullNameCtx());
                    runs("short_name", group->getAbbreviatedNameCtx());
                }
                if (group->bracket) {
                    using enum details::Bracket::BracketStyle;
                    const auto style = group->bracket->style;
                    m_json.field("bracket",
                        style == None                                                   ? "none"
                            : style == ThickLine                                        ? "line"
                            : style == PianoBrace                                       ? "brace"
                            : style == DeskBracket                                      ? "sub_bracket"
                                                                                        : "bracket");
                    m_json.optional("bracket_dx", group->bracket->horzAdjLeft);
                    m_json.optional("bracket_on_one_staff", group->bracket->showOnSingleStaff);
                }
                using enum details::StaffGroup::DrawBarlineStyle;
                m_json.field("barlines",
                    group->drawBarlines == ThroughStaves ? "through" : group->drawBarlines == Mensurstriche ? "between" : "staves");
                if (group->ownBarline) {
                    m_json.field("barline", barline(group->barlineType));
                }
            });
        }
    }

    // --- Measures --------------------------------------------------------

    void measures()
    {
        const auto all = m_doc->getOthers()->getArray<others::Measure>(SCORE_PARTID);
        for (const auto& measure : all) {
            const auto id = measure->getCmper();
            item("Measure " + std::to_string(id), [&] {
                m_json.field("id", id);
                m_json.field("width", measure->width);
                m_json.optional("space_before", measure->frontSpaceExtra);
                m_json.optional("space_after", measure->backSpaceExtra);
                if (const auto spacer = measure->calcMinLegacyPickupSpacer(); spacer != 0) {
                    time("pickup_spacer", spacer);
                }
                keySignature(*measure->createKeySignature());
                timeSignature("time", *measure->createTimeSignature());
                if (measure->useDisplayTimesig) {
                    timeSignature("shown_time", *measure->createDisplayTimeSignature());
                }
                using enum others::Measure::ShowKeySigMode;
                if (measure->showKey != IfNeeded) {
                    m_json.field("show_key", measure->showKey == Always);
                }
                if (measure->showTime != others::Measure::ShowTimeSigMode::IfNeeded) {
                    m_json.field("show_time", measure->showTime == others::Measure::ShowTimeSigMode::Always);
                }
                m_json.field("barline", barline(measure->barlineType));
                if (measure->leftBarlineType != others::Measure::BarlineType::OptionsDefault) {
                    m_json.field("left_barline", barline(measure->leftBarlineType));
                }
                m_json.optional("repeat_start", measure->forwardRepeatBar);
                m_json.optional("repeat_end", measure->backwardsRepeatBar);
                m_json.optional("break_system", measure->beginNewSystem);
                m_json.optional("break_page", measure->pageBreak);
                m_json.optional("break_multirest", measure->breakMmRest);
                m_json.optional("hide_cautionary", measure->hideCaution);
                m_json.optional("full_names", measure->showFullNames);
                if (measure->noMeasNum) {
                    m_json.field("uncounted", true);
                }
                if (const auto number = measure->calcDisplayNumberText()) {
                    m_json.field("number", *number);
                }
                repeats(measure);
            });
        }
    }

    static std::string_view jump(others::RepeatActionType action)
    {
        using enum others::RepeatActionType;
        switch (action) {
        case JumpAuto: return "auto";
        case JumpAbsolute:
        case JumpRelative: return "measure";
        case JumpToMark: return "mark";
        case Stop: return "stop";
        case NoJump: return "none";
        }
        return "none";
    }

    void repeats(const MusxInstance<others::Measure>& measure)
    {
        const auto id = measure->getCmper();
        if (measure->backwardsRepeatBar) {
            if (const auto back = m_doc->getOthers()->get<others::RepeatBack>(SCORE_PARTID, id)) {
                m_json.optional("repeat_times", back->passNumber);
                if (const auto target = back->calcTargetMeasure()) {
                    m_json.field("repeat_to", *target);
                }
            }
        }
        if (const auto ending = m_doc->getOthers()->get<others::RepeatEndingStart>(SCORE_PARTID, id)) {
            m_json.key("ending");
            object([&] {
                m_json.field("text", ending->createEndingText());
                m_json.field("measures", ending->calcEndingLength());
                m_json.optional("open", ending->calcIsOpen());
                m_json.optional("hidden", ending->hidden);
                if (const auto passes = m_doc->getOthers()->get<others::RepeatPassList>(SCORE_PARTID, id)) {
                    list("passes", [&] {
                        for (const int pass : passes->values) {
                            m_json.value(pass);
                        }
                    });
                }
            });
        }
        const auto texts = m_doc->getOthers()->getArray<others::TextRepeatAssign>(SCORE_PARTID, id);
        if (texts.empty()) {
            return;
        }
        list("jumps", [&] {
            for (const auto& assign : texts) {
                const auto def = m_doc->getOthers()->get<others::TextRepeatDef>(SCORE_PARTID, assign->textRepeatId);
                const auto text = m_doc->getOthers()->get<others::TextRepeatText>(SCORE_PARTID, assign->textRepeatId);
                object([&] {
                    m_json.field("text", text ? text->text : std::string{});
                    if (def && def->font) {
                        m_json.field("font", def->font->getName());
                        m_json.field("size", def->font->fontSize);
                        if (text) {
                            symbolNames(*def->font, text->text);
                        }
                        m_json.field("align",
                            def->justification == AlignJustify::Left ? "left" : def->justification == AlignJustify::Right ? "right" : "center");
                    }
                    pair("offset", assign->horzPos, assign->vertPos);
                    m_json.field("action", jump(assign->jumpAction));
                    if (const auto target = assign->calcTargetMeasure()) {
                        m_json.field("target", *target);
                    }
                    m_json.optional("hidden", assign->hidden);
                });
            }
        });
    }

    void numberRegions()
    {
        for (const auto& region : m_doc->getOthers()->getArray<others::MeasureNumberRegion>(SCORE_PARTID)) {
            item("A measure number region", [&] {
                m_json.field("from_measure", region->startMeas);
                m_json.field("to_measure", region->endMeas);
                m_json.field("first_number", region->getStartNumber());
                m_json.optional("prefix", region->prefix);
                m_json.optional("suffix", region->suffix);
                m_json.optional("letters", region->base != 10);
                m_json.optional("hidden", region->hidePage);
                if (const auto& data = region->scoreData) {
                    m_json.optional("at_system_start", data->showOnStart);
                    if (data->showOnEvery) {
                        m_json.field("every", data->incidence);
                    }
                    if (data->startFont) {
                        m_json.field("font", data->startFont->getName());
                        m_json.field("size", data->startFont->fontSize);
                        m_json.optional("bold", data->startFont->bold);
                        m_json.optional("italic", data->startFont->italic);
                        m_json.optional("absolute", data->startFont->absolute);
                    }
                    m_json.optional("on_top", data->showOnTop);
                    m_json.optional("on_bottom", data->showOnBottom);
                    m_json.optional("only_there", data->excludeOthers);
                    const bool atStart = data->showOnStart || !data->showOnEvery;
                    pair("offset", atStart ? data->startXdisp : data->multipleXdisp, atStart ? data->startYdisp : data->multipleYdisp);
                }
            });
        }
    }

    // --- Notes -----------------------------------------------------------

    void cells()
    {
        const auto measures = m_doc->getOthers()->getArray<others::Measure>(SCORE_PARTID);
        for (const auto staffId : m_staves) {
            const auto staff = m_doc->getOthers()->get<others::Staff>(SCORE_PARTID, staffId);
            for (const auto& measure : measures) {
                const auto measureId = static_cast<MeasCmper>(measure->getCmper());
                const auto hold = details::GFrameHoldContext(m_doc, SCORE_PARTID, staffId, measureId);
                if (!hold) {
                    continue;
                }
                item("Measure " + std::to_string(measureId) + " of staff " + std::to_string(staffId),
                    [&] { cell(*staff, *measure, hold); });
            }
        }
    }

    void cell(const others::Staff& staff, const others::Measure& measure, const details::GFrameHoldContext& hold)
    {
        const auto measureId = static_cast<MeasCmper>(measure.getCmper());
        m_json.field("staff", staff.getCmper());
        m_json.field("measure", measureId);
        if (staff.floatKeys || staff.floatTime) {
            if (const auto own = m_doc->getDetails()->get<details::IndependentStaffDetails>(SCORE_PARTID, staff.getCmper(), measure.getCmper())) {
                if (own->hasKey && own->keySig) {
                    keySignature(*own->keySig);
                }
                if (own->hasTime) {
                    timeSignature("time", *own->createTimeSignature());
                }
            }
        }
        list("clefs", [&] {
            staff.iterateClefsAtMeasure(measureId, false, [&](const others::Staff::ClefChange& change) {
                object([&] {
                    m_json.field("clef", change.clefIndex);
                    time("at", change.position);
                    if (change.showClefMode != ShowClefMode::WhenNeeded) {
                        m_json.field("show", change.showClefMode == ShowClefMode::Always);
                    }
                    m_json.optional("after_barline", change.afterBarline);
                    m_json.optional("dx", change.xEvpuOffset);
                    m_json.optional("dy", change.yEvpuPos);
                    if (change.percent != 100) {
                        m_json.optional("percent", change.percent);
                    }
                });
                return true;
            });
        });
        list("layers", [&] {
            for (LayerIndex layer = 0; layer < 4; ++layer) {
                const auto frame = hold.createEntryFrame(layer);
                if (!frame || frame->getEntries().empty()) {
                    continue;
                }
                object([&] {
                    m_json.field("layer", layer + 1);
                    list("entries", [&] {
                        for (std::size_t i = 0; i < frame->getEntries().size(); ++i) {
                            entry(EntryInfoPtr(frame, i));
                        }
                    });
                    if (!frame->tupletInfo.empty()) {
                        list("tuplets", [&] {
                            for (const auto& tuplet : frame->tupletInfo) {
                                this->tuplet(tuplet);
                            }
                        });
                    }
                });
            }
        });
    }

    void tuplet(const EntryFrame::TupletInfo& info)
    {
        const auto& def = *info.tuplet;
        object([&] {
            m_json.field("first", info.startIndex);
            m_json.field("last", info.endIndex);
            m_json.field("number", def.displayNumber);
            m_json.field("number_edu", def.displayDuration);
            m_json.field("in_place_of", def.referenceNumber);
            m_json.field("in_place_of_edu", def.referenceDuration);
            m_json.optional("hidden", def.hidden);
            m_json.optional("tremolo", info.calcIsTremolo());
            using enum options::TupletOptions::NumberStyle;
            m_json.field("shows",
                def.numStyle == Nothing          ? "nothing"
                    : def.numStyle == Number     ? "number"
                    : def.numStyle == UseRatio   ? "ratio"
                                                 : "ratio_with_notes");
            using Bracket = options::TupletOptions::BracketStyle;
            m_json.field("bracket", def.brackStyle == Bracket::Nothing ? "none" : def.brackStyle == Bracket::Slur ? "slur" : "bracket");
            using Auto = options::TupletOptions::AutoBracketStyle;
            m_json.field("bracket_when",
                def.autoBracketStyle == Auto::Always ? "always" : def.autoBracketStyle == Auto::UnbeamedOnly ? "unbeamed" : "not_on_beam_side");
            using Side = options::TupletOptions::PositioningStyle;
            m_json.field("side",
                def.posStyle == Side::Manual          ? "manual"
                    : def.posStyle == Side::BeamSide  ? "beam"
                    : def.posStyle == Side::NoteSide  ? "note"
                    : def.posStyle == Side::Above     ? "above"
                                                      : "below");
            if (def.tupOffX || def.tupOffY) {
                pair("offset", def.tupOffX, def.tupOffY);
            }
            if (def.brackOffX || def.brackOffY) {
                pair("bracket_offset", def.brackOffX, def.brackOffY);
            }
        });
    }

    void entry(const EntryInfoPtr& info)
    {
        const auto entry = info->getEntry();
        object([&] {
            m_json.field("id", entry->getEntryNumber());
            m_json.field("edu", entry->duration);
            time("at", info->elapsedDuration);
            time("lasts", info->actualDuration);
            m_json.optional("voice2", entry->voice2);
            m_json.optional("hidden", entry->isHidden);
            if (entry->graceNote) {
                m_json.field("grace", info->graceIndex);
                m_json.optional("slash", info.calcGraceNoteSlash());
            }
            m_json.optional("dx", entry->hOffsetScore);
            if (const auto size = info.calcEntrySize(); size != 100) {
                m_json.field("percent", size);
            }
            if (entry->freezeStemScore) {
                m_json.field("stem", entry->upStemScore ? "up" : "down");
            }
            if (info.calcCanBeBeamed() && !info.calcUnbeamed()) {
                const auto previous = info.getPreviousInBeamGroup();
                if (previous) {
                    m_json.field("beam_left", true);
                    if (const auto broken = info.calcLowestBeamStart(); entry->secBeam && broken > 1) {
                        m_json.field("beam_break", broken);
                    }
                }
                if (info.getNextInBeamGroup()) {
                    m_json.field("beam_right", true);
                }
            }
            m_json.optional("flat_beam", entry->flatBeam);
            m_json.optional("no_playback", entry->noPlayback);
            m_json.optional("no_ledger_lines", entry->noLeger);
            if (entry->isNote) {
                list("notes", [&] {
                    for (std::size_t i = 0; i < entry->notes.size(); ++i) {
                        note(NoteInfoPtr(info, i));
                    }
                });
            } else {
                m_json.field("rest", true);
                m_json.optional("whole_measure", info.calcIsFullMeasureRest());
                if (!entry->floatRest && !entry->notes.empty()) {
                    m_json.field("rest_position", NoteInfoPtr(info, 0).calcNoteProperties().staffPosition);
                }
            }
            entryMarks(info, *entry);
            lyrics(info, *entry);
        });
    }

    void note(const NoteInfoPtr& note)
    {
        object([&] {
            m_json.field("id", note->getNoteId());
            const auto concert = note.calcNoteProperties({.pitchMode = PitchMode::Concert});
            const auto written = note.calcNoteProperties({.pitchMode = PitchMode::Written});
            pitch("pitch", concert);
            if (concert.noteName != written.noteName || concert.octave != written.octave || concert.alteration != written.alteration) {
                pitch("written", written);
            }
            m_json.optional("tie", note.calcHasTieStart());
            m_json.optional("tie_end", note.calcHasTieEnd());
            // Ties without a partner: ringing on, or coming from an earlier ending.
            m_json.optional("tie_to_nothing", note.calcHasTieStart() && !note.calcTieTo());
            m_json.optional("tie_from_nothing", note.calcHasTieEnd() && !note.calcTieFrom());
            if (note.calcHasTieStart() || note.calcHasTieEnd()) {
                const auto direction = note.calcFreezeTieDirection();
                if (direction == CurveContourDirection::Up || direction == CurveContourDirection::Down) {
                    m_json.field("tie_side", direction == CurveContourDirection::Up ? "above" : "below");
                }
            }
            if (note->freezeAcci) {
                m_json.field("accidental", note->showAcci);
            }
            m_json.optional("parentheses", note->parenAcci);
            if (note->crossStaff) {
                if (const auto staff = note.calcStaff(); staff != note.getEntryInfo().getStaff()) {
                    m_json.field("staff", staff);
                }
            }
            const auto head = note.calcNoteheadInfo();
            if (head.source != NoteInfoPtr::NoteheadInfo::Source::Default && head.font) {
                if (head.character) {
                    symbol("head", *head.font, head.character);
                }
                if (head.percent != 100) {
                    m_json.field("percent", head.percent);
                }
                m_json.optional("dx", head.horzOffset);
                m_json.optional("dy", head.vertOffset);
            }
            m_json.optional("no_playback", note->noPlayback);
        });
    }

    void entryMarks(const EntryInfoPtr& info, const Entry& entry)
    {
        if (!entry.articDetail) {
            return;
        }
        const auto all = m_doc->getDetails()->getArray<details::ArticulationAssign>(SCORE_PARTID, entry.getEntryNumber());
        list("articulations", [&] {
            for (const auto& assign : all) {
                object([&] {
                    m_json.field("def", assign->articDef);
                    m_json.optional("hidden", assign->hide);
                    if (assign->horzOffset || assign->vertOffset) {
                        pair("offset", assign->horzOffset, assign->vertOffset);
                    }
                    if (assign->overridePlacement) {
                        m_json.field("above", assign->aboveEntry);
                    }
                    if (const auto selected = assign->calcSelectedSymbolContext(info)) {
                        m_json.optional("alternate", selected->symbol.usesAlternate);
                    }
                });
            }
        });
        for (const auto& assign : all) {
            m_articulations.insert(assign->articDef);
        }
    }

    template <typename T>
    void lyric(const EntryInfoPtr& info, const Entry& entry, std::string_view kind)
    {
        for (const auto& assign : m_doc->getDetails()->getArray<T>(SCORE_PARTID, entry.getEntryNumber())) {
            const auto text = assign->getLyricText();
            if (!text || assign->syllable == 0 || assign->syllable > text->syllables.size()) {
                warn("A lyric in measure " + std::to_string(info.getMeasure()) + " points to a missing syllable.");
                continue;
            }
            const auto& syllable = *text->syllables[assign->syllable - 1];
            object([&] {
                m_json.field("kind", kind);
                m_json.field("number", assign->lyricNumber);
                m_json.field("text", syllable.syllable);
                m_json.optional("hyphen_before", syllable.hasHyphenBefore);
                m_json.optional("hyphen_after", syllable.hasHyphenAfter);
                if (const auto end = assign->calcWordExtensionEndpoint()) {
                    m_json.field("extends_to", end->getEntry()->getEntryNumber());
                }
                if (const auto display = assign->calcDisplayNumberText()) {
                    m_json.field("shown_number", *display);
                }
                if (assign->horzOffset || assign->vertOffset) {
                    pair("offset", assign->horzOffset, assign->vertOffset);
                }
            });
        }
    }

    void lyrics(const EntryInfoPtr& info, const Entry& entry)
    {
        if (!entry.lyricDetail) {
            return;
        }
        list("lyrics", [&] {
            lyric<details::LyricAssignVerse>(info, entry, "verse");
            lyric<details::LyricAssignChorus>(info, entry, "chorus");
            lyric<details::LyricAssignSection>(info, entry, "section");
        });
    }

    // --- Markings --------------------------------------------------------

    void articulations()
    {
        for (const auto id : m_articulations) {
            const auto def = m_doc->getOthers()->get<others::ArticulationDef>(SCORE_PARTID, id);
            if (!def) {
                warn("Articulation " + std::to_string(id) + " is used but not defined.");
                continue;
            }
            item("Articulation " + std::to_string(id), [&] {
                m_json.field("id", id);
                if (!def->mainIsShape && def->fontMain) {
                    symbol("main", *def->fontMain, def->charMain);
                }
                if (!def->altIsShape && def->fontAlt) {
                    symbol("alternate", *def->fontAlt, def->charAlt);
                }
                m_json.optional("shape", def->mainIsShape);
                m_json.optional("outside_staff", def->outsideStaff);
                m_json.optional("on_screen_only", def->noPrint);
            });
        }
    }

    static std::string_view category(others::MarkingCategory::CategoryType type)
    {
        using enum others::MarkingCategory::CategoryType;
        switch (type) {
        case Dynamics: return "dynamics";
        case TempoMarks: return "tempo";
        case TempoAlterations: return "tempo_change";
        case ExpressiveText: return "expressive";
        case TechniqueText: return "technique";
        case RehearsalMarks: return "rehearsal";
        default: return "other";
        }
    }
    static std::string_view horizontal(others::HorizontalMeasExprAlign align)
    {
        using enum others::HorizontalMeasExprAlign;
        switch (align) {
        case LeftBarline: return "left_barline";
        case Manual: return "manual";
        case LeftOfAllNoteheads: return "left_of_notes";
        case LeftOfPrimaryNotehead: return "left_of_note";
        case Stem: return "stem";
        case CenterPrimaryNotehead: return "center_of_note";
        case CenterAllNoteheads: return "center_of_notes";
        case RightOfAllNoteheads: return "right_of_notes";
        case StartTimeSig: return "time_signature";
        case AfterClefKeyTime: return "after_clef_key_time";
        case StartOfMusic: return "music_start";
        case CenterOverBarlines: return "center_of_measure";
        case CenterOverMusic: return "center_of_music";
        case RightBarline: return "right_barline";
        }
        return "manual";
    }
    static std::string_view vertical(others::VerticalMeasExprAlign align)
    {
        using enum others::VerticalMeasExprAlign;
        switch (align) {
        case AboveStaff: return "above_staff";
        case Manual: return "manual";
        case RefLine: return "reference_line";
        case BelowStaff: return "below_staff";
        case TopNote: return "top_note";
        case BottomNote: return "bottom_note";
        case AboveEntry: return "above_entry";
        case BelowEntry: return "below_entry";
        case AboveStaffOrEntry: return "above_staff_or_entry";
        case BelowStaffOrEntry: return "below_staff_or_entry";
        }
        return "manual";
    }

    // The straight lines of a drawing: both ends and the thickness, all in 1/64
    // EVPU. Empty when it has anything else, because half a drawing misleads.
    void strokes(const others::ShapeDef& shape)
    {
        struct Place
        {
            double x{}, y{}, scaleX{1}, scaleY{1};
        };
        struct Line
        {
            double x1, y1, x2, y2, thickness;
        };
        constexpr double UNIT = 64;
        constexpr std::size_t MOST = 1000;
        std::optional<Place> group;
        Place place;
        // A group does not change how thick its lines are, as Finale's PDFs show.
        double penScale = 1;
        double x = 0, y = 0, startX = 0, startY = 0, thickness = 0;
        std::vector<Line> path, lines;
        bool isSimple = true;

        const auto inside = [](const Place& outer, const auto& start) {
            return Place{outer.x + outer.scaleX * start.originX, outer.y + outer.scaleY * start.originY,
                outer.scaleX * start.scaleX / 1000, outer.scaleY * start.scaleY / 1000};
        };
        const auto draw = [&](double toX, double toY) {
            path.push_back({place.x + place.scaleX * x, place.y + place.scaleY * y, place.x + place.scaleX * toX,
                place.y + place.scaleY * toY, thickness * penScale});
            x = toX;
            y = toY;
        };
        shape.iterateInstructions([&](const ShapeDefInstruction::Decoded& step) {
            using enum ShapeDefInstructionType;
            const auto is = [&]<typename Data>(auto&& use) {
                const auto* data = std::get_if<Data>(&step.data);
                isSimple = isSimple && data;
                if (data) {
                    use(*data);
                }
            };
            switch (step.type) {
            case StartGroup:
                is.template operator()<ShapeDefInstruction::StartGroup>([&](const auto& start) {
                    // Groups in groups and turned drawings are rare.
                    isSimple = isSimple && !group && !start.rotation;
                    group = inside({}, start);
                });
                break;
            case EndGroup: group.reset(); break;
            case StartObject:
                is.template operator()<ShapeDefInstruction::StartObject>([&](const auto& start) {
                    isSimple = isSimple && !start.rotation;
                    place = inside(group.value_or(Place{}), start);
                    penScale = (std::abs(start.scaleX) + std::abs(start.scaleY)) / 2000.0;
                    x = y = startX = startY = 0;
                });
                break;
            case RMoveTo:
                is.template operator()<ShapeDefInstruction::RMoveTo>([&](const auto& by) {
                    startX = x += by.dx;
                    startY = y += by.dy;
                });
                break;
            case RLineTo:
                is.template operator()<ShapeDefInstruction::RLineTo>([&](const auto& by) { draw(x + by.dx, y + by.dy); });
                break;
            case ClosePath: draw(startX, startY); break;
            case LineWidth:
                is.template operator()<ShapeDefInstruction::LineWidth>([&](const auto& width) { thickness = width.efix; });
                break;
            case SetDash:
                is.template operator()<ShapeDefInstruction::SetDash>([&](const auto& dash) { isSimple = isSimple && !dash.spaceLength; });
                break;
            case Stroke:
                lines.insert(lines.end(), path.begin(), path.end());
                path.clear();
                break;
            case VerticalMode: break;
            default: isSimple = false;
            }
            return isSimple && lines.size() + path.size() < MOST;
        });
        if (!isSimple || lines.size() + path.size() >= MOST) {
            return;
        }
        for (const auto& line : lines) {
            m_json.open('[');
            for (const auto value : {line.x1 * UNIT, line.y1 * UNIT, line.x2 * UNIT, line.y2 * UNIT, line.thickness}) {
                m_json.value(static_cast<int>(std::lround(std::clamp(value, -1e9, 1e9))));
            }
            m_json.close(']');
        }
    }

    void expressions()
    {
        for (const auto& assign : m_doc->getOthers()->getArray<others::MeasureExprAssign>(SCORE_PARTID)) {
            const auto measure = assign->getCmper();
            // Finale's playback adds its own hidden marks. They are not part of the score.
            if (assign->createdByHp || !assign->calcIsAssignedInRequestedPart()) {
                continue;
            }
            item("An expression in measure " + std::to_string(measure), [&] {
                m_json.field("measure", measure);
                m_json.field("staff", assign->staffAssign);
                if (const auto shown = assign->calcAssignedStaffId(); shown != assign->staffAssign) {
                    m_json.field("on_staff", shown);
                }
                time("at", assign->eduPosition);
                m_json.optional("layer", assign->layer);
                m_json.optional("grace", assign->graceNoteIndex);
                if (assign->horzEvpuOff || assign->vertEvpuOff) {
                    pair("offset", assign->horzEvpuOff, assign->vertEvpuOff);
                }
                m_json.optional("hidden", assign->hidden);
                inParts(*assign, [&](const others::MeasureExprAssign& own) {
                    if (own.horzEvpuOff == assign->horzEvpuOff && own.vertEvpuOff == assign->vertEvpuOff && own.hidden == assign->hidden) {
                        return false;
                    }
                    pair("offset", own.horzEvpuOff, own.vertEvpuOff);
                    m_json.optional("hidden", own.hidden);
                    return true;
                });
                m_json.optional("staff_list", assign->staffGroup);
                using enum others::MeasureExprAssign::ShowStaffList;
                if (assign->showStaffList != ScoreAndPart) {
                    m_json.field("only_in", assign->showStaffList == ScoreOnly ? "score" : "parts");
                }
                const auto group = assign->getMarkingCategory();
                const auto place = [&](const auto& def) {
                    const bool fromCategory = def->useCategoryPos && group;
                    m_json.field("horizontal", horizontal(fromCategory ? group->horzAlign : def->horzMeasExprAlign));
                    m_json.field("vertical", vertical(fromCategory ? group->vertAlign : def->vertMeasExprAlign));
                    pair("default_offset", fromCategory ? group->horzOffset : def->measXAdjust,
                        fromCategory ? group->vertOffsetBaseline : def->yAdjustBaseline);
                    m_json.optional("entry_offset", fromCategory ? group->vertOffsetEntry : def->yAdjustEntry);
                    const auto justify = fromCategory ? group->justification : def->horzExprJustification;
                    m_json.field("align", justify == AlignJustify::Left ? "left" : justify == AlignJustify::Right ? "right" : "center");
                };
                if (const auto def = assign->getTextExpression()) {
                    m_json.field("kind", category(group ? group->categoryType : others::MarkingCategory::CategoryType::Misc));
                    runs("text", assign->getRawTextCtx(SCORE_PARTID));
                    place(def);
                    if (def->hasEnclosure) {
                        if (const auto enclosure = def->getEnclosure()) {
                            using enum others::Enclosure::Shape;
                            m_json.field("enclosure",
                                enclosure->shape == Rectangle ? "rectangle" : enclosure->shape == Ellipse ? "ellipse" : "other");
                        }
                    }
                    if (def->playbackType != others::PlaybackType::None) {
                        m_json.optional("playback_value", def->value);
                    }
                } else if (const auto shape = assign->getShapeExpression()) {
                    m_json.field("kind", "shape");
                    if (const auto drawing = shape->getShape()) {
                        list("strokes", [&] { strokes(*drawing); });
                    }
                    place(shape);
                } else {
                    throw std::runtime_error("its definition is missing");
                }
            });
        }
    }

    // What linked parts have in another way than the score. `body` writes what
    // is different and says whether anything is.
    template <typename T, typename F>
    void inParts(const T& inScore, F&& body)
    {
        const auto& others = m_doc->getOthers();
        list("in_parts", [&] {
            for (const auto& source : others->template getAllSources<T>(inScore.getCmper(), inScore.getInci())) {
                const auto part = source->getSourcePartId();
                const auto own = part == SCORE_PARTID ? nullptr : others->template get<T>(part, inScore.getCmper(), inScore.getInci());
                if (!own) {
                    continue;
                }
                const auto mark = m_json.mark();
                bool differs = false;
                object([&] {
                    m_json.field("part", part);
                    differs = body(*own);
                });
                if (!differs) {
                    m_json.rewind(mark);
                }
            }
        });
    }

    static std::string_view shapeKind(others::SmartShape::ShapeType type)
    {
        using enum others::SmartShape::ShapeType;
        switch (type) {
        case SlurDown:
        case SlurUp:
        case SlurAuto: return "slur";
        case DashSlurDown:
        case DashSlurUp:
        case DashSlurAuto:
        case DashContourSlurDown:
        case DashContourSlurUp:
        case DashContourSlurAuto: return "dashed_slur";
        case Crescendo: return "crescendo";
        case Decrescendo: return "decrescendo";
        case OctaveUp: return "octave_up";
        case OctaveDown: return "octave_down";
        case TwoOctaveUp: return "two_octaves_up";
        case TwoOctaveDown: return "two_octaves_down";
        case Trill: return "trill";
        case TrillExtension: return "trill_line";
        case Glissando:
        case TabSlide: return "glissando";
        case BendHat:
        case BendCurve: return "bend";
        case CustomLine: return "custom_line";
        case DashLine:
        case DashLineUp:
        case DashLineDown:
        case DashLineUpBoth:
        case DashLineDownBoth:
        case DashLineUpLeft:
        case DashLineDownLeft:
        case DashLineUpDown:
        case DashLineDownUp: return "dashed_line";
        case Hyphen: return "lyric_hyphen";
        case WordExtension: return "lyric_extension";
        default: return "line";
        }
    }

    // Whether a plain or dashed line turns towards the staff at its right end.
    static bool hasEndHook(others::SmartShape::ShapeType type)
    {
        using enum others::SmartShape::ShapeType;
        switch (type) {
        case SolidLineDown:
        case SolidLineUp:
        case SolidLineDownBoth:
        case SolidLineUpBoth:
        case SolidLineUpDown:
        case SolidLineDownUp:
        case DashLineDown:
        case DashLineUp:
        case DashLineDownBoth:
        case DashLineUpBoth:
        case DashLineUpDown:
        case DashLineDownUp: return true;
        default: return false;
        }
    }

    void endpoint(std::string_view name, const others::SmartShape::TerminationSeg& end)
    {
        m_json.key(name);
        object([&] {
            const auto& point = *end.endPoint;
            m_json.field("staff", point.calcStaff());
            m_json.field("measure", point.calcMeasure());
            time("at", point.calcPosition());
            m_json.optional("entry", point.entryNumber);
            const auto& nudge = *end.endPointAdj;
            if (nudge.calcHorzOffset() || nudge.calcVertOffset()) {
                pair("offset", nudge.calcHorzOffset(), nudge.calcVertOffset());
            }
            if (end.breakAdj && end.breakAdj->active) {
                pair("break_offset", end.breakAdj->horzOffset, end.breakAdj->vertOffset);
            }
        });
    }

    void controlPoints(std::string_view name, const std::shared_ptr<smartshape::ControlPointAdjustment>& points)
    {
        if (points && points->active) {
            list(name, [&] {
                m_json.value(points->startCtlPtX);
                m_json.value(points->startCtlPtY);
                m_json.value(points->endCtlPtX);
                m_json.value(points->endCtlPtY);
            });
        }
    }

    void shapes()
    {
        for (const auto& shape : m_doc->getOthers()->getArray<others::SmartShape>(SCORE_PARTID)) {
            // Finale leaves deleted shapes in the file.
            if (!shape->calcIsValid() || !shape->startTermSeg->endPoint->calcIsAssigned()) {
                continue;
            }
            item("A line or slur in measure " + std::to_string(shape->startTermSeg->endPoint->measId), [&] {
                m_json.field("kind", shapeKind(shape->shapeType));
                endpoint("start", *shape->startTermSeg);
                endpoint("end", *shape->endTermSeg);
                m_json.optional("on_notes", shape->entryBased);
                m_json.optional("start_note", shape->startNoteId);
                m_json.optional("end_note", shape->endNoteId);
                m_json.optional("hidden", shape->hidden);
                m_json.optional("end_hook", hasEndHook(shape->shapeType));
                if (shape->calcIsSlur()) {
                    const auto direction = shape->calcDefinitionContourDirection();
                    if (direction == CurveContourDirection::Up || direction == CurveContourDirection::Down) {
                        m_json.field("side", direction == CurveContourDirection::Up ? "above" : "below");
                    }
                    controlPoints("curve", shape->fullCtlPtAdj);
                    controlPoints("curve_before_break", shape->startTermSeg->ctlPtAdj);
                    controlPoints("curve_after_break", shape->endTermSeg->ctlPtAdj);
                }
                inParts(*shape, [&](const others::SmartShape& own) {
                    const auto place = [](const others::SmartShape& of) {
                        const auto& [start, end] = std::pair(of.startTermSeg->endPointAdj, of.endTermSeg->endPointAdj);
                        const auto& bow = of.fullCtlPtAdj;
                        const auto control = [&](Evpu smartshape::ControlPointAdjustment::* value) {
                            return of.calcIsSlur() && bow && bow->active ? (*bow).*value : 0;
                        };
                        using Bow = smartshape::ControlPointAdjustment;
                        return std::array<Evpu, 8>{start->calcHorzOffset(), start->calcVertOffset(), end->calcHorzOffset(), end->calcVertOffset(),
                            control(&Bow::startCtlPtX), control(&Bow::startCtlPtY), control(&Bow::endCtlPtX), control(&Bow::endCtlPtY)};
                    };
                    const auto here = place(own);
                    if (here == place(*shape)) {
                        return false;
                    }
                    pair("start", here[0], here[1]);
                    pair("end", here[2], here[3]);
                    list("curve", [&] {
                        for (const auto value : std::span(here).subspan(4)) {
                            m_json.value(value);
                        }
                    });
                    return true;
                });
                if (shape->lineStyleId) {
                    if (const auto line = m_doc->getOthers()->get<others::SmartShapeCustomLine>(SCORE_PARTID, shape->lineStyleId)) {
                        customLine(*line);
                    }
                }
            });
        }
    }

    void customLine(const others::SmartShapeCustomLine& line)
    {
        m_json.key("line");
        object([&] {
            using enum others::SmartShapeCustomLine::LineStyle;
            m_json.field("style", line.lineStyle == Char ? "symbol" : line.lineStyle == Dashed ? "dashed" : "solid");
            if (line.lineStyle == Char) {
                symbol("symbol", *line.charParams->font, line.charParams->lineChar);
            } else {
                m_json.field("width_64ths", line.lineStyle == Dashed ? line.dashedParams->lineWidth : line.solidParams->lineWidth);
            }
            runs("start_text", line.getLeftStartRawTextCtx(SCORE_PARTID));
            runs("continued_text", line.getLeftContRawTextCtx(SCORE_PARTID));
            runs("end_text", line.getRightEndRawTextCtx(SCORE_PARTID));
            runs("center_text", line.getCenterFullRawTextCtx(SCORE_PARTID));
            using enum others::SmartShapeCustomLine::LineCapType;
            const auto cap = [&](std::string_view name, auto type, Efix length) {
                if (type == Hook) {
                    m_json.field(name, length);
                }
            };
            cap("start_hook_64ths", line.lineCapStartType, line.lineCapStartHookLength);
            cap("end_hook_64ths", line.lineCapEndType, line.lineCapEndHookLength);
        });
    }

    void chords()
    {
        for (const auto& chord : m_doc->getDetails()->getArray<details::ChordAssign>(SCORE_PARTID)) {
            const auto measureId = chord->getCmper2();
            const auto measure = m_doc->getOthers()->get<others::Measure>(SCORE_PARTID, measureId);
            if (!measure) {
                continue;
            }
            item("A chord in measure " + std::to_string(measureId), [&] {
                m_json.field("staff", chord->getCmper1());
                m_json.field("measure", measureId);
                time("at", chord->horzEdu);
                const auto key = measure->createKeySignature(static_cast<StaffCmper>(chord->getCmper1()));
                const auto degree = [&](std::string_view name, int scale, int alteration) {
                    // Stored as a step of the key, like the notes.
                    const auto found = key->calcPitch(scale - 1, alteration, KeySignature::KeyContext::Concert);
                    pair(name, static_cast<int>(found.noteName), found.alteration);
                };
                if (chord->showRoot) {
                    degree("root", chord->rootScaleNum, chord->rootAlter);
                    m_json.optional("root_lower_case", chord->rootLowerCase);
                }
                if (chord->showAltBass) {
                    degree("bass", chord->bassScaleNum, chord->bassAlter);
                }
                if (chord->showSuffix) {
                    list("suffix", [&] {
                        for (const auto& part : chord->getChordSuffix()) {
                            object([&] {
                                using enum others::ChordSuffixElement::Prefix;
                                if (part->prefix != None) {
                                    m_json.field("sign",
                                        part->prefix == Minus ? "-" : part->prefix == Plus ? "+" : part->prefix == Sharp ? "#" : "b");
                                }
                                if (part->isNumber) {
                                    m_json.field("number", static_cast<std::uint32_t>(part->symbol));
                                } else {
                                    symbol("symbol", *part->font, part->symbol);
                                }
                                pair("offset", part->xdisp, part->ydisp);
                            });
                        }
                    });
                }
                m_json.optional("fretboard", chord->showFretboard);
                if (chord->horzOff || chord->vertOff) {
                    pair("offset", chord->horzOff, chord->vertOff);
                }
            });
        }
    }

    void measureTexts()
    {
        for (const auto& text : m_doc->getDetails()->getArray<details::MeasureTextAssign>(SCORE_PARTID)) {
            item("Text in measure " + std::to_string(text->getCmper2()), [&] {
                m_json.field("staff", text->getCmper1());
                m_json.field("measure", text->getCmper2());
                time("at", text->xDispEdu);
                pair("offset", text->xDispEvpu, text->yDisp);
                m_json.optional("hidden", text->hidden);
                runs("text", text->getRawTextCtx(SCORE_PARTID));
            });
        }
    }

    // --- Pages -----------------------------------------------------------

    void parts()
    {
        for (const auto& part : others::PartDefinition::getInUserOrder(m_doc)) {
            const auto id = part->getCmper();
            item("Part " + std::to_string(id), [&] {
                m_json.field("id", id);
                m_json.field("name", part->getName());
                m_json.field("layout_known", part->isLayoutCalculated());
                list("staves", [&] {
                    for (const auto& staff : m_doc->calcUniqueScrollViewStaves(id)) {
                        m_json.value(staff->staffId);
                    }
                });
                list("pages", [&] { pages(id); });
                list("systems", [&] { systems(id); });
                list("texts", [&] { pageTexts(id); });
                if (id != SCORE_PARTID) {
                    list("widths", [&] { widths(id); });
                }
                list("multirests", [&] {
                    for (const auto& rest : m_doc->getOthers()->getArray<others::MultimeasureRest>(id)) {
                        m_json.open('[');
                        m_json.value(rest->getStartMeasure());
                        m_json.value(rest->calcNumberOfMeasures());
                        m_json.close(']');
                    }
                });
            });
        }
    }

    // The widths of the measures that a part spaces in its own way.
    void widths(Cmper part)
    {
        for (const auto& measure : m_doc->getOthers()->getArray<others::Measure>(part)) {
            const auto score = m_doc->getOthers()->get<others::Measure>(SCORE_PARTID, measure->getCmper());
            if (!score || score->width != measure->width) {
                m_json.open('[');
                m_json.value(measure->getCmper());
                m_json.value(measure->width);
                m_json.close(']');
            }
        }
    }

    // Everything about pages is written as it is drawn, with Finale's page and
    // system sizes applied, in 1/64 EVPU.
    static long long drawn(double evpu) { return std::llround(evpu * 64); }
    static double value(const Fraction& scale) { return scale.toDouble(); }

    void pages(Cmper part)
    {
        for (const auto& page : m_doc->getOthers()->getArray<others::Page>(part)) {
            object([&] {
                const auto format = page->calcDrawnFormat();
                m_json.field("width", drawn(format.width));
                m_json.field("height", drawn(format.height));
                m_json.field("left", drawn(format.marginLeft));
                m_json.field("top", drawn(format.marginTop));
                m_json.field("right", drawn(format.marginRight));
                m_json.field("bottom", drawn(format.marginBottom));
                if (!page->isBlank()) {
                    m_json.field("first_system", page->firstSystemId);
                }
            });
        }
    }

    void systems(Cmper part)
    {
        for (const auto& system : m_doc->getOthers()->getArray<others::StaffSystem>(part)) {
            const auto id = system->getCmper();
            const auto page = system->getPage();
            if (!page) {
                continue;
            }
            object([&] {
                const double pageScale = value(page->calcPageScaling());
                const double scale = value(system->calcEffectiveScaling());
                m_json.field("id", id);
                m_json.field("from_measure", system->startMeas);
                m_json.field("to_measure", system->getLastMeasure());
                m_json.field("percent", std::llround(scale * 100));
                if (const auto margins = system->calcDrawnHorizontalMargins()) {
                    m_json.field("left", drawn(margins->left));
                    m_json.field("right", drawn(margins->right));
                }
                // From the margin or the system above to the top line of the first staff.
                m_json.field("above", drawn((-system->top - system->distanceToPrev) * pageScale));
                // Finale counts from the top line of the last staff, which is 96 EVPU high.
                // Unlike the space above, this follows the size of the system too.
                m_json.field("below", drawn((-system->bottom - 96) * scale));
                m_json.optional("space_before_music", drawn(system->extraStartSystemSpace * scale));
                m_json.optional("space_after_music", drawn(system->extraEndSystemSpace * scale));
                m_json.optional("locked", static_cast<bool>(m_doc->getOthers()->get<others::SystemLock>(part, static_cast<Cmper>(system->startMeas))));
                list("staves", [&] {
                    for (const auto& staff : m_doc->getOthers()->getArray<others::StaffUsed>(part, id)) {
                        m_json.open('[');
                        m_json.value(staff->staffId);
                        m_json.value(drawn(-staff->distFromTop * scale));
                        m_json.value(std::llround(value(system->calcStaffScaling(staff->staffId)) * 100));
                        m_json.close(']');
                    }
                });
            });
        }
    }

    void pageTexts(Cmper part)
    {
        for (const auto& assign : m_doc->getOthers()->getArray<others::PageTextAssign>(part)) {
            object([&] {
                const auto first = assign->calcStartPageNumber(part).value_or(1);
                m_json.field("from_page", first);
                if (const auto page = m_doc->getOthers()->get<others::Page>(part, static_cast<Cmper>(first))) {
                    m_json.field("percent", std::llround(value(page->calcPageScaling()) * 100));
                }
                if (!assign->isMultiAssignedThruLastPage()) {
                    m_json.field("to_page", assign->calcEndPageNumber(part).value_or(first));
                }
                using enum others::PageTextAssign::PageAssignType;
                if (assign->oddEven != AllPages) {
                    m_json.field("pages", assign->oddEven == Odd ? "odd" : "even");
                }
                const auto side = [&](std::string_view name, auto align) {
                    using Side = options::TextOptions::HorizontalAlignment;
                    m_json.field(name, align == Side::Left ? "left" : align == Side::Right ? "right" : "center");
                };
                side("horizontal", assign->hPosLp);
                pair("offset", assign->xDisp, assign->yDisp);
                if (assign->indRpPos) {
                    side("right_page_horizontal", assign->hPosRp);
                    pair("right_page_offset", assign->rightPgXDisp, assign->rightPgYDisp);
                }
                using Vertical = options::TextOptions::VerticalAlignment;
                m_json.field("vertical",
                    assign->vPos == Vertical::Top ? "top" : assign->vPos == Vertical::Bottom ? "bottom" : "center");
                m_json.optional("from_page_edge_x", assign->hPosPageEdge);
                m_json.optional("from_page_edge_y", assign->vPosPageEdge);
                m_json.optional("hidden", assign->hidden);
                if (const auto block = assign->getTextBlock()) {
                    using enum options::TextOptions::TextJustify;
                    m_json.field("justify", block->justify == Left ? "left" : block->justify == Right ? "right" : block->justify == Center ? "center" : "full");
                    m_json.optional("width", block->width);
                    m_json.optional("line_spacing", block->lineSpacingPercentage.value_or(0));
                }
                runs("text", assign->getRawTextCtx(part, first));
            });
        }
    }

    void messages()
    {
        // A damaged file can repeat one problem thousands of times.
        constexpr std::size_t most = 200;
        std::set<std::string> seen;
        for (std::size_t i = 0; i < m_messages.size() && seen.size() < most; ++i) {
            const auto message = m_messages[i];
            if (seen.insert(message.text).second) {
                object([&] {
                    m_json.field("level", message.level);
                    m_json.field("text", message.text);
                });
            }
        }
    }

    Json& m_json;
    DocumentPtr m_doc;
    std::vector<Message>& m_messages;
    std::vector<StaffCmper> m_staves;
    std::set<Cmper> m_articulations;
};

} // namespace

void writeScore(Json& json, const DocumentPtr& document, std::vector<Message>& messages)
{
    Writer(json, document, messages).write();
}

} // namespace melodia
