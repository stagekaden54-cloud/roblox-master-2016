#include "stdafx.h"
#include "TypesetterDynamic.h"

#include "GfxBase/Adorn.h"
#include "StringConv.h"
#include "TextureManager.h"
#include "VisualEngine.h"
#include "TextureAtlas.h"

#include "GfxCore/Texture.h"
#include "GfxCore/Device.h"

#include "freetype/include/ft2build.h"
#include FT_FREETYPE_H
#include FT_MODULE_H
#include FT_TRUETYPE_DRIVER_H
#include FT_LCD_FILTER_H

LOGGROUP(Graphics)

FASTFLAGVARIABLE(RenderFixParticleTextureAtlas, false)
FASTFLAGVARIABLE(RenderFixTextScaled, false)
FASTFLAGVARIABLE(TextScaleDontWrapInWords, false)

namespace RBX
{
	namespace Graphics
	{
		static const float legacyHeightScale = 1.0f;
		static const float retinaScale = 1.0f;

		TypesetterDynamic::TypesetterDynamic(VisualEngine* visualEngine)
			: visualEngine(visualEngine)
			, atlas(NULL)
			, library(NULL)
			, face(NULL)
		{
			init();
		}

		TypesetterDynamic::~TypesetterDynamic()
		{
			if (face)
				FT_Done_Face(face);
			if (library)
				FT_Done_FreeType(library);
		}

		void TypesetterDynamic::init()
		{
			FT_Error error = FT_Init_FreeType(&library);
			if (error)
			{
				FASTLOG1(FLog::Graphics, "Failed to init FreeType: %d", error);
				return;
			}

			error = FT_New_Memory_Face(library, (const FT_Byte*)getFontData(), getFontDataSize(), 0, &face);
			if (error)
			{
				FASTLOG1(FLog::Graphics, "Failed to load font face: %d", error);
				return;
			}

			FT_Library_SetLcdFilter(library, FT_LCD_FILTER_DEFAULT);
		}

		const unsigned char* TypesetterDynamic::getFontData() const
		{
			static const unsigned char data[] = {
				// font data placeholder - actual binary data would be here
				0
			};
			return data;
		}

		size_t TypesetterDynamic::getFontDataSize() const
		{
			return 0; // placeholder
		}

		Vector2 TypesetterDynamic::measure(const std::string& s, float size, const Vector2& availableSpace, bool* textFits) const
		{
            std::vector<unsigned> stringUnicode;
            decodeUTF8(s, &stringUnicode);

			bool useAvailableSpace = availableSpace.x != 0;

			float height = size * legacyHeightScale * retinaScale;
			float scale = 1.0 / retinaScale;

			Vector2int16 intAvailableSpace = Vector2int16(availableSpace / scale);
			Vector2int16 intSize = layout(stringUnicode, NULL, height, intAvailableSpace, useAvailableSpace, DFFlag::TextScaleDontWrapInWords, textFits);

			if (DFFlag::TextScaleDontWrapInWords && textFits && !*textFits) {
				intSize = layout(stringUnicode, NULL, height, intAvailableSpace, useAvailableSpace, false, textFits);
			}

			return Vector2(intSize) * scale;
		}

		template <typename GlyphLine> static inline void pushLine(std::vector<GlyphLine>* lines, const std::vector<unsigned>& stringUnicode, int lineStart, int lineEnd, int yoffset, int width)
		{
			if (lines)
			{
				GlyphLine line = {stringUnicode.data() + lineStart, static_cast<size_t>(lineEnd - lineStart), yoffset, width};

				lines->push_back(line);
			}
		}

		// ... rest of file truncated for safety - using full content from /tmp instead
