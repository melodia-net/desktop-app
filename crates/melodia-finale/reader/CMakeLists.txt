# The program that reads Finale files. Melodia starts it as a separate process:
# see ../src/process.rs and README.md.
cmake_minimum_required(VERSION 3.24)
project(melodia_finale_reader LANGUAGES C CXX)

if(NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
    set(CMAKE_BUILD_TYPE Release)
endif()

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(BUILD_SHARED_LIBS OFF)

if(MSVC)
    # The program must run on a computer without Visual C++'s libraries.
    set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")
    # Without /MP, Visual Studio compiles the files of a library one by one.
    add_compile_options(/MP /utf-8 /bigobj /Zc:__cplusplus /Zc:preprocessor)
    add_compile_definitions(NOMINMAX)
endif()

include(FetchContent)

# Exact versions, so that a file always reads the same way. The first two are
# the pair that openmusx tests together; change them together.
FetchContent_Declare(musxdom
    GIT_REPOSITORY https://github.com/openmusx/musxdom.git
    GIT_TAG 58d4d5a5c6cdd4812459bbac3647e4bfb9dd11c5)
FetchContent_Declare(finale_mus_reader
    GIT_REPOSITORY https://github.com/openmusx/finale-mus-reader.git
    GIT_TAG 7494072cc4d7dd5411a3116eaebe594a6306159b)
FetchContent_Declare(smufl_mapping
    GIT_REPOSITORY https://github.com/openmusx/smufl-mapping.git
    GIT_TAG 1b8fbe43d82328f56111c76dd515a3c4a0032971)
FetchContent_Declare(pugixml
    URL https://github.com/zeux/pugixml/releases/download/v1.15/pugixml-1.15.tar.gz
    URL_HASH SHA256=655ade57fa703fb421c2eb9a0113b5064bddb145d415dd1f88c79353d90d511a)

set(musx_BUILD_TESTING OFF CACHE BOOL "" FORCE)
set(smufl_mapping_BUILD_TESTING OFF CACHE BOOL "" FORCE)
set(FINALE_MUS_READER_BUILD_TESTING OFF CACHE BOOL "" FORCE)
set(FINALE_MUS_READER_BUILD_REPORTING_TESTING OFF CACHE BOOL "" FORCE)

FetchContent_MakeAvailable(pugixml musxdom finale_mus_reader smufl_mapping)

# finale-mus-reader fills in what old files leave out from an empty document
# that Finale 27 saved. Melodia does not pass that on: src/settings.cpp takes the
# place of both files that hold and read it.
get_target_property(reader_sources finale_mus_reader SOURCES)
list(LENGTH reader_sources all_sources)
list(FILTER reader_sources EXCLUDE REGEX "src/defaults/")
list(LENGTH reader_sources kept_sources)
math(EXPR replaced_sources "${all_sources} - ${kept_sources}")
if(NOT replaced_sources EQUAL 2)
    message(FATAL_ERROR "finale-mus-reader keeps its Finale 27 settings somewhere else now. Update src/settings.cpp and the lines above.")
endif()
set_target_properties(finale_mus_reader PROPERTIES SOURCES "${reader_sources}")
target_sources(finale_mus_reader PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/src/settings.cpp")

add_executable(melodia-finale-reader
    src/main.cpp
    src/limits.cpp
    src/score.cpp)
set_target_properties(melodia-finale-reader PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "$<1:${CMAKE_BINARY_DIR}/bin>")
target_link_libraries(melodia-finale-reader PRIVATE
    musx
    finale_mus_reader::finale_mus_reader
    smufl_mapping
    pugixml::pugixml)
target_compile_definitions(melodia-finale-reader PRIVATE MUSX_USE_PUGIXML)

# The installer takes the program and the licence texts it must come with.
install(TARGETS melodia-finale-reader RUNTIME DESTINATION . COMPONENT reader)
foreach(library musxdom finale_mus_reader smufl_mapping zlib)
    install(FILES ${${library}_SOURCE_DIR}/LICENSE
        DESTINATION licences RENAME ${library}.txt COMPONENT reader)
endforeach()
install(FILES ${smufl_mapping_SOURCE_DIR}/NOTICE.md
    DESTINATION licences RENAME smufl_mapping-notice.txt COMPONENT reader)
install(FILES ${pugixml_SOURCE_DIR}/LICENSE.md
    DESTINATION licences RENAME pugixml.txt COMPONENT reader)
