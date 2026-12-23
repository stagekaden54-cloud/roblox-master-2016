#pragma once

extern "C" {
#ifndef _WIN32
#include <wwwsys.h>
#endif

#include <HTParse.h>
}

// w3c-libwww defines PARSE_ANCHOR as a bit flag. The Windows SDK urlmon.h
// uses the same name as a PARSEACTION enumerator, so drop the macro after
// importing the libwww parser API.
#ifdef PARSE_ANCHOR
#undef PARSE_ANCHOR
#endif
