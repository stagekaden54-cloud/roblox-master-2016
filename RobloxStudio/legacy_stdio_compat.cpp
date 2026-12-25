// Compatibility shim for prebuilt static libraries built with the VS2010/VS2012 CRT.
// Those objects reference __iob_func; the modern UCRT does not export it.
#include <stdio.h>

#if defined(_MSC_VER) && (_MSC_VER >= 1900)
extern "C" FILE* __cdecl __iob_func(void)
{
	static FILE iob[] = { *stdin, *stdout, *stderr };
	return iob;
}
#endif
