// The settings that take the place of what an old .mus file leaves out.
//
// finale-mus-reader comes with an empty document saved by Finale 27 for this.
// Melodia does not pass that document on: CMakeLists.txt builds this file
// instead of src/defaults in finale-mus-reader. Everything here is written for
// Melodia, from music theory, from the published numbers of Finale's clefs and
// Maestro's characters, and from plain round measures.
//
// Some settings are here only because finale-mus-reader needs them to exist.
// Melodia never reads those, so they stay empty.
//
// Measures are in EVPU: 288 to the inch, 24 from one staff line to the next.

#include <array>
#include <string>
#include <string_view>

#include "defaults/default_document.h"
#include "musx/dom/Options.h"
#include "musx/dom/Others.h"

namespace {

using Text = std::string_view;

std::string element(Text name, Text content)
{
    return std::string("<").append(name).append(">").append(content).append("</").append(name).append(">");
}

std::string element(Text name, int value)
{
    return element(name, std::to_string(value));
}

std::string element(Text name, Text attribute, Text value, Text content = {})
{
    return std::string("<").append(name).append(" ").append(attribute).append("=\"").append(value).append("\">").append(content).append("</").append(
        name).append(">");
}

std::string numbered(Text name, int number, Text content = {})
{
    return element(name, "cmper", std::to_string(number), content);
}

constexpr int musicFont = 0;
constexpr int textFont = 1;

std::string fonts()
{
    constexpr std::array music{"music", "key", "clef", "time", "chordAcci", "multiMeasRest", "flags", "accis", "altNotSlash", "altNotNum", "rests",
        "reptDots", "noteheads", "augDots", "timePlus", "articulation", "percussion", "timeParts", "timePlusParts", "smartShape8va", "smartShape8vb",
        "smartShape15ma", "smartShape15mb", "smartShapeTrill", "smartShapeWiggle"};
    constexpr std::array words{"chord", "ending", "tuplet", "textBlock", "lyricVerse", "lyricChorus", "lyricSection", "tablature", "chordSuffix",
        "expression", "repeat", "fretboard", "measNumb", "staffNames", "abbrvStaffNames", "groupNames", "abbrvGroupNames", "bendCurveFull",
        "bendCurveWhole", "bendCurveFrac"};
    std::string xml;
    for (const Text type : music) {
        xml += element("font", "type", type, element("fontID", musicFont) + element("fontSize", 24));
    }
    for (const Text type : words) {
        xml += element("font", "type", type, element("fontID", textFont) + element("fontSize", 12));
    }
    return xml;
}

// Finale's clefs in the order of their numbers. Positions count half spaces
// from the top line, downwards being negative.
std::string clefs()
{
    struct Clef
    {
        int middleC;
        int position;
        int character; // in Maestro
    };
    constexpr std::array all{
        Clef{-10, -6, '&'}, // treble
        Clef{-4, -4, 'B'},  // alto
        Clef{-2, -2, 'B'},  // tenor
        Clef{2, -2, '?'},   // bass
        Clef{-10, -4, 214}, // percussion
        Clef{-3, -6, 'V'},  // treble, sounding an octave lower
        Clef{9, -2, 't'},   // bass, sounding an octave lower
        Clef{0, -4, '?'},   // baritone, with an F clef
        Clef{-12, -8, '&'}, // French violin
        Clef{0, 0, 'B'},    // baritone, with a C clef
        Clef{-6, -6, 'B'},  // mezzo-soprano
        Clef{-8, -8, 'B'},  // soprano
        Clef{-10, -4, 139}, // percussion, the other sign
        Clef{-17, -6, 160}, // treble, sounding an octave higher
        Clef{-5, -2, 230},  // bass, sounding an octave higher
        Clef{-10, -6, 0},   // none
        Clef{-10, 0, 0},    // tablature
        Clef{-10, 0, 0},    // tablature, the other sign
    };
    constexpr std::size_t firstTablatureClef = 16;
    std::string xml;
    for (std::size_t i = 0; i < all.size(); ++i) {
        std::string content = element("adjust", all[i].middleC) + element("clefYDisp", all[i].position);
        if (all[i].character != 0) {
            content += element("clefChar", all[i].character);
        }
        if (i >= firstTablatureClef) {
            // musxdom knows a tablature clef by its being a drawing on the top line.
            content += "<isShape/>";
        }
        xml += element("clefDef", "index", std::to_string(i), content);
    }
    return xml;
}

// A4 with margins of half an inch.
std::string page()
{
    std::string xml = element("pageHeight", 3368) + element("pageWidth", 2381) + element("pagePercent", 100) + element("sysPercent", 100)
        + element("rawStaffHeight", 4 * 24 * 16);
    for (const std::string side : {"left", "right"}) {
        xml += element(side + "PageMarginTop", -144) + element(side + "PageMarginLeft", 144) + element(side + "PageMarginBottom", 144)
            + element(side + "PageMarginRight", -144);
    }
    return xml;
}

std::string smartShapes()
{
    std::string xml = element("crescHeight", 32) + element("shortHairpinOpeningWidth", 32) + element("hookLength", 24)
        + element("ssLineStyleCmpGlissando", 1) + element("ssLineStyleCmpTabSlide", 1) + element("ssLineStyleCmpTabBendCurve", 1);
    for (const Text span : {"shortSpan", "mediumSpan", "longSpan", "extraLongSpan"}) {
        xml += element("slurControlStyle", "type", span);
    }
    return xml;
}

std::string options()
{
    std::string xml = element("fontOptions", fonts()) + element("clefOptions", clefs())
        + element("pageFormatOptions", element("pageFormatScore", page()) + element("pageFormatParts", page()))
        + element("smartShapeOptions", smartShapes()) + element("barlineOptions", "<drawBarlines/>")
        + element("repeatOptions", "<addPeriod/>" + element("bracketHookLen", 72))
        + element("chordOptions", element("chordPercent", 100) + element("fretPercent", 100)) + element("graceNoteOptions", element("gracePerc", 60))
        + element("textOptions", element("textLineSpacingPercent", 100));

    std::string names;
    for (const Text name : {"namePos", "namePosAbbrv", "groupNameFullPos", "groupNameAbbrvPos"}) {
        names += element(name, element("horzOff", -48) + element("justify", "right") + element("halign", "right"));
    }
    xml += element("staffOptions", element("staffSeparation", -288) + names);

    std::string colors;
    for (int i = 0; i < 12; ++i) {
        colors += element("noteColor", "id", std::to_string(i));
    }
    xml += element("noteRestOptions", colors);

    for (const Text name : {"accidentalOptions", "alternateNotationOptions", "augmentationDotOptions", "beamOptions", "flagOptions", "keySignatureOptions",
             "lineCurveOptions", "lyricOptions", "miscOptions", "multimeasureRestOptions", "musicSpacingOptions", "musicSymbolOptions",
             "pianoBraceBracketOptions", "playbackOptions", "stemOptions", "tieOptions", "timeSignatureOptions", "tupletOptions"}) {
        xml += element(name, "");
    }
    return xml;
}

std::string others()
{
    const auto font = [](int number, Text name, int symbols) {
        return numbered("fontName", number, element("charsetBank", "Win") + element("charsetVal", symbols) + element("name", name));
    };
    std::string xml = font(musicFont, "Maestro", 2) + font(textFont, "Times New Roman", 0);
    for (int layer = 0; layer < 4; ++layer) {
        xml += numbered("layerAtts", layer, "<playback/><spacing/>");
    }
    // Rests hang from or sit on the middle line.
    xml += numbered("staffSpec", 1,
        element("staffLines", 5) + element("lineSpace", 24) + element("dwRestOffset", -4) + element("wRestOffset", -4) + element("hRestOffset", -4)
            + element("otherRestOffset", -4) + element("stemReversal", -4) + element("topRepeatDotOff", -3) + element("botRepeatDotOff", -5));
    xml += numbered("ssLineStyle", 1, element("lineStyle", "solid") + element("solidParams", element("lineWidth", 128)));

    struct Category
    {
        Text type;
        int size;
        Text effect;
    };
    constexpr std::array categories{Category{"dynamics", 12, ""}, Category{"tempoMarks", 14, "bold"}, Category{"tempoAlts", 12, "italic"},
        Category{"expressiveText", 12, "italic"}, Category{"techniqueText", 12, ""}, Category{"rehearsalMarks", 14, "bold"}, Category{"misc", 12, ""}};
    for (std::size_t i = 0; i < categories.size(); ++i) {
        const auto& [type, size, effect] = categories[i];
        const auto face = [](int id, int points) { return element("fontID", id) + element("fontSize", points); };
        const auto words = face(textFont, size) + (effect.empty() ? std::string() : element("efx", "<" + std::string(effect) + "/>"));
        xml += numbered("markingsCategory", static_cast<int>(i) + 1,
            element("categoryType", type) + element("textFont", words) + element("musicFont", face(musicFont, 24))
                + element("numberFont", face(textFont, 12)));
    }
    return xml;
}

// How far words and chord symbols are from the top line of the staff: two
// spaces above it, or three below the staff, and two more for each further
// line of lyrics.
std::string details()
{
    const auto baseline = [](Text name, int distance) {
        return std::string("<").append(name).append(" cmper1=\"0\" cmper2=\"0\">").append(element("basedisp", distance)).append("</").append(name).append(">");
    };
    std::string xml = baseline("baselinesChords", 48) + baseline("baselinesExprAboveStaff", 48) + baseline("baselinesExprBelowStaff", -168);
    for (const std::string name : {"baselinesLyricsVerse", "baselinesLyricsChorus", "baselinesLyricsSection"}) {
        for (int line = 0; line < 10; ++line) {
            xml += "<" + name + " cmper1=\"0\" cmper2=\"0\" inci=\"" + std::to_string(line) + "\">" + element("basedisp", -168 - 48 * line)
                + element("lyricNumber", line + 1) + "</" + name + ">";
        }
    }
    return xml;
}

const std::string& settings()
{
    static const std::string xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>"
                                   "<finale version=\"27.4\" xmlns=\"http://www.makemusic.com/2012/finale\">"
        + element("options", options()) + element("others", others()) + element("details", details()) + "</finale>";
    return xml;
}

} // namespace

namespace finale_mus_reader::defaults {

ParsedDefaultDocument parseDefault(XmlParser parseXml, DocumentParser parseDocument, SourcePlatform platform)
{
    const auto& xml = settings();
    ParsedDefaultDocument result;
    result.platform = platform == SourcePlatform::Windows ? SourcePlatform::Windows : SourcePlatform::MacOS;
    result.xmlDocument = parseXml(xml.data(), xml.size());
    result.referenceDocument = parseDocument(xml.data(), xml.size());
    const auto root = result.xmlDocument->getRootElement();
    result.options = root->getFirstChildElement("options");
    result.others = root->getFirstChildElement("others");
    // These two name fonts and shapes by their numbers here, which mean something
    // else in the file being read. finale-mus-reader fills them in by itself.
    result.optionsFilter = [](const musx::xml::XmlElementPtr& node) {
        const auto name = node->getTagName();
        return name != musx::dom::options::FontOptions::XmlNodeName && name != musx::dom::options::ClefOptions::XmlNodeName;
    };
    result.optionLikeOthersFilter = [](const musx::xml::XmlElementPtr& node) {
        return node->getTagName() == musx::dom::others::LayerAttributes::XmlNodeName;
    };
    return result;
}

} // namespace finale_mus_reader::defaults
