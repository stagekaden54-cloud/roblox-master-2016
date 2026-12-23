/*
 * OpenSSL and other third-party objects expect the default cdecl zlib ABI.
 * The Windows Client builds zlib, Boost.Iostreams, and G3D with ZLIB_WINAPI,
 * so those libraries export stdcall names such as _inflate@8. Provide cdecl
 * entry points that forward to the stdcall implementations.
 */

#if defined(_MSC_VER)
#pragma comment(linker, "/alternatename:_zlibVersion_winapi@0=_zlibVersion@0")
#pragma comment(linker, "/alternatename:_deflate_winapi@8=_deflate@8")
#pragma comment(linker, "/alternatename:_deflateEnd_winapi@4=_deflateEnd@4")
#pragma comment(linker, "/alternatename:_inflate_winapi@8=_inflate@8")
#pragma comment(linker, "/alternatename:_inflateEnd_winapi@4=_inflateEnd@4")
#pragma comment(linker, "/alternatename:_deflateInit__winapi@16=_deflateInit_@16")
#pragma comment(linker, "/alternatename:_inflateInit__winapi@12=_inflateInit_@12")
#pragma comment(linker, "/alternatename:_deflateInit2__winapi@32=_deflateInit2_@32")
#pragma comment(linker, "/alternatename:_inflateInit2__winapi@16=_inflateInit2_@16")
#pragma comment(linker, "/alternatename:_deflateReset_winapi@4=_deflateReset@4")
#pragma comment(linker, "/alternatename:_inflateReset_winapi@4=_inflateReset@4")
#pragma comment(linker, "/alternatename:_compress_winapi@16=_compress@16")
#pragma comment(linker, "/alternatename:_compress2_winapi@20=_compress2@20")
#pragma comment(linker, "/alternatename:_compressBound_winapi@4=_compressBound@4")
#pragma comment(linker, "/alternatename:_uncompress_winapi@16=_uncompress@16")
#pragma comment(linker, "/alternatename:_adler32_winapi@12=_adler32@12")
#pragma comment(linker, "/alternatename:_crc32_winapi@12=_crc32@12")
#pragma comment(linker, "/alternatename:_zError_winapi@4=_zError@4")
#endif

#ifdef ZLIB_WINAPI
#undef ZLIB_WINAPI
#endif

#include "../zlib.h"

const char * __stdcall zlibVersion_winapi(void);
int __stdcall deflate_winapi(z_streamp strm, int flush);
int __stdcall deflateEnd_winapi(z_streamp strm);
int __stdcall inflate_winapi(z_streamp strm, int flush);
int __stdcall inflateEnd_winapi(z_streamp strm);
int __stdcall deflateInit__winapi(z_streamp strm, int level, const char *version, int stream_size);
int __stdcall inflateInit__winapi(z_streamp strm, const char *version, int stream_size);
int __stdcall deflateInit2__winapi(z_streamp strm, int level, int method, int windowBits, int memLevel, int strategy, const char *version, int stream_size);
int __stdcall inflateInit2__winapi(z_streamp strm, int windowBits, const char *version, int stream_size);
int __stdcall deflateReset_winapi(z_streamp strm);
int __stdcall inflateReset_winapi(z_streamp strm);
int __stdcall compress_winapi(Bytef *dest, uLongf *destLen, const Bytef *source, uLong sourceLen);
int __stdcall compress2_winapi(Bytef *dest, uLongf *destLen, const Bytef *source, uLong sourceLen, int level);
uLong __stdcall compressBound_winapi(uLong sourceLen);
int __stdcall uncompress_winapi(Bytef *dest, uLongf *destLen, const Bytef *source, uLong sourceLen);
uLong __stdcall adler32_winapi(uLong adler, const Bytef *buf, uInt len);
uLong __stdcall crc32_winapi(uLong crc, const Bytef *buf, uInt len);
const char * __stdcall zError_winapi(int err);

const char * zlibVersion(void)
{
	return zlibVersion_winapi();
}

int deflate(z_streamp strm, int flush)
{
	return deflate_winapi(strm, flush);
}

int deflateEnd(z_streamp strm)
{
	return deflateEnd_winapi(strm);
}

int inflate(z_streamp strm, int flush)
{
	return inflate_winapi(strm, flush);
}

int inflateEnd(z_streamp strm)
{
	return inflateEnd_winapi(strm);
}

int deflateInit_(z_streamp strm, int level, const char *version, int stream_size)
{
	return deflateInit__winapi(strm, level, version, stream_size);
}

int inflateInit_(z_streamp strm, const char *version, int stream_size)
{
	return inflateInit__winapi(strm, version, stream_size);
}

int deflateInit2_(z_streamp strm, int level, int method, int windowBits, int memLevel, int strategy, const char *version, int stream_size)
{
	return deflateInit2__winapi(strm, level, method, windowBits, memLevel, strategy, version, stream_size);
}

int inflateInit2_(z_streamp strm, int windowBits, const char *version, int stream_size)
{
	return inflateInit2__winapi(strm, windowBits, version, stream_size);
}

int deflateReset(z_streamp strm)
{
	return deflateReset_winapi(strm);
}

int inflateReset(z_streamp strm)
{
	return inflateReset_winapi(strm);
}

int compress(Bytef *dest, uLongf *destLen, const Bytef *source, uLong sourceLen)
{
	return compress_winapi(dest, destLen, source, sourceLen);
}

int compress2(Bytef *dest, uLongf *destLen, const Bytef *source, uLong sourceLen, int level)
{
	return compress2_winapi(dest, destLen, source, sourceLen, level);
}

uLong compressBound(uLong sourceLen)
{
	return compressBound_winapi(sourceLen);
}

int uncompress(Bytef *dest, uLongf *destLen, const Bytef *source, uLong sourceLen)
{
	return uncompress_winapi(dest, destLen, source, sourceLen);
}

uLong adler32(uLong adler, const Bytef *buf, uInt len)
{
	return adler32_winapi(adler, buf, len);
}

uLong crc32(uLong crc, const Bytef *buf, uInt len)
{
	return crc32_winapi(crc, buf, len);
}

const char * zError(int err)
{
	return zError_winapi(err);
}
