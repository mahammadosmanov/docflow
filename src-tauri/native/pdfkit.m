#import <Foundation/Foundation.h>
#import <PDFKit/PDFKit.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

static int render_page_bitmap(PDFDocument *document, size_t pageIndex, int dpi,
                              NSBitmapImageRep **output) {
    if (document == nil || output == NULL || dpi < 72 || dpi > 600) {
        return -1;
    }
    if (pageIndex >= document.pageCount) {
        return -2;
    }
    *output = nil;
    PDFPage *page = [document pageAtIndex:pageIndex];
    NSRect bounds = [page boundsForBox:kPDFDisplayBoxCropBox];
    CGFloat scale = ((CGFloat)dpi) / 72.0;
    NSSize size = NSMakeSize(MAX(1.0, bounds.size.width * scale),
                             MAX(1.0, bounds.size.height * scale));
    if (!isfinite(size.width) || !isfinite(size.height) ||
        size.width > 20000.0 || size.height > 20000.0 ||
        size.width * size.height > 100000000.0) {
        return -5;
    }
    NSImage *image = [page thumbnailOfSize:size forBox:kPDFDisplayBoxCropBox];
    NSData *tiff = image.TIFFRepresentation;
    if (tiff == nil) {
        return -3;
    }
    NSBitmapImageRep *bitmap = [NSBitmapImageRep imageRepWithData:tiff];
    if (bitmap == nil) {
        return -3;
    }
    *output = bitmap;
    return 0;
}

static int render_page_png_from_bitmap(NSBitmapImageRep *bitmap, NSData **output) {
    if (bitmap == nil || output == NULL) {
        return -3;
    }
    NSData *png = [bitmap representationUsingType:NSBitmapImageFileTypePNG
                                         properties:@{}];
    if (png == nil) {
        return -4;
    }
    *output = png;
    return 0;
}

static int render_page_png_data(PDFDocument *document, size_t pageIndex, int dpi,
                                NSData **output) {
    NSBitmapImageRep *bitmap = nil;
    int status = render_page_bitmap(document, pageIndex, dpi, &bitmap);
    return status == 0 ? render_page_png_from_bitmap(bitmap, output) : status;
}

void *docflow_pdf_session_open(const char *path) {
    if (path == NULL) {
        return NULL;
    }
    @autoreleasepool {
        NSString *filePath = [NSString stringWithUTF8String:path];
        if (filePath == nil) {
            return NULL;
        }
        PDFDocument *document = [[PDFDocument alloc]
            initWithURL:[NSURL fileURLWithPath:filePath]];
        if (document == nil || document.isLocked) {
            return NULL;
        }
        return (__bridge_retained void *)document;
    }
}

void docflow_pdf_session_close(void *reference) {
    if (reference != NULL) {
        (void)CFBridgingRelease(reference);
    }
}

int docflow_pdf_session_page_text(void *reference, size_t pageIndex, char **output) {
    if (reference == NULL || output == NULL) {
        return -1;
    }
    *output = NULL;
    @autoreleasepool {
        PDFDocument *document = (__bridge PDFDocument *)reference;
        if (pageIndex >= document.pageCount) {
            return -2;
        }
        NSString *text = [document pageAtIndex:pageIndex].string;
        if (text == nil) {
            text = @"";
        }
        if ([text lengthOfBytesUsingEncoding:NSUTF8StringEncoding] > 1048576) {
            return -5;
        }
        const char *utf8 = text.UTF8String;
        if (utf8 == NULL) {
            return -3;
        }
        *output = strdup(utf8);
        return *output == NULL ? -4 : 0;
    }
}

int docflow_pdf_session_render_page(void *reference, const char *output, int dpi,
                                    size_t pageIndex) {
    if (reference == NULL || output == NULL || dpi < 72 || dpi > 600) {
        return -1;
    }
    @autoreleasepool {
        PDFDocument *document = (__bridge PDFDocument *)reference;
        NSString *outputPath = [NSString stringWithUTF8String:output];
        if (outputPath == nil || pageIndex >= document.pageCount) {
            return -2;
        }
        NSData *png = nil;
        int status = render_page_png_data(document, pageIndex, dpi, &png);
        if (status != 0 || ![png writeToFile:outputPath atomically:YES]) {
            return status != 0 ? status : -4;
        }
        return 0;
    }
}

int docflow_pdf_session_render_page_gray_bytes(void *reference, int dpi,
                                               size_t pageIndex, unsigned char **output,
                                               size_t *outputLength, size_t *width,
                                               size_t *height, int *outputKind) {
    if (reference == NULL || output == NULL || outputLength == NULL || width == NULL ||
        height == NULL || outputKind == NULL) {
        return -1;
    }
    *output = NULL;
    *outputLength = 0;
    *width = 0;
    *height = 0;
    *outputKind = 0;
    @autoreleasepool {
        PDFDocument *document = (__bridge PDFDocument *)reference;
        NSBitmapImageRep *bitmap = nil;
        int status = render_page_bitmap(document, pageIndex, dpi, &bitmap);
        if (status != 0) {
            return status;
        }

        const NSUInteger bitmapWidth = bitmap.pixelsWide;
        const NSUInteger bitmapHeight = bitmap.pixelsHigh;
        const NSUInteger maxPixels = 100000000U;
        if (bitmapWidth == 0 || bitmapHeight == 0 ||
            bitmapWidth > maxPixels / bitmapHeight) {
            return -5;
        }

        const NSInteger stride = bitmap.bytesPerRow;
        if (bitmap.hasAlpha && !bitmap.isPlanar && bitmap.bitsPerSample == 8 &&
            bitmap.samplesPerPixel == 4 && bitmap.bitsPerPixel == 32 &&
            bitmap.bitmapFormat == 0 &&
            ([bitmap.colorSpaceName isEqualToString:NSDeviceRGBColorSpace] ||
             [bitmap.colorSpaceName isEqualToString:NSCalibratedRGBColorSpace]) &&
            stride >= (NSInteger)(bitmapWidth * 4) && (NSUInteger)stride <= SIZE_MAX / bitmapHeight) {
            unsigned char *gray = malloc(bitmapWidth * bitmapHeight);
            if (gray == NULL) {
                return -7;
            }
            const unsigned char *pixels = bitmap.bitmapData;
            BOOL opaque = pixels != NULL;
            for (NSUInteger y = 0; opaque && y < bitmapHeight; ++y) {
                const unsigned char *row = pixels + y * stride;
                for (NSUInteger x = 0; x < bitmapWidth; ++x) {
                    if (row[x * 4 + 3] != 255) {
                        opaque = NO;
                        break;
                    }
                }
            }
            if (opaque) {
                for (NSUInteger y = 0; y < bitmapHeight; ++y) {
                    const unsigned char *row = pixels + y * stride;
                    unsigned char *grayRow = gray + y * bitmapWidth;
                    for (NSUInteger x = 0; x < bitmapWidth; ++x) {
                        const unsigned char *pixel = row + x * 4;
                        grayRow[x] = (unsigned char)((77U * pixel[0] +
                            150U * pixel[1] + 29U * pixel[2] + 128U) >> 8);
                    }
                }
                *output = gray;
                *outputLength = bitmapWidth * bitmapHeight;
                *width = bitmapWidth;
                *height = bitmapHeight;
                *outputKind = 1;
                return 0;
            }
            free(gray);
        }

        NSData *png = nil;
        status = render_page_png_from_bitmap(bitmap, &png);
        if (status != 0) {
            return status;
        }
        if (png.length == 0 || png.length > maxPixels) {
            return -6;
        }
        unsigned char *bytes = malloc(png.length);
        if (bytes == NULL) {
            return -7;
        }
        memcpy(bytes, png.bytes, png.length);
        *output = bytes;
        *outputLength = png.length;
        *outputKind = 2;
        return 0;
    }
}

void docflow_pdfkit_free_bytes(unsigned char *value) {
    free(value);
}

void docflow_pdfkit_free(char *value) {
    free(value);
}

/* Keep standalone rendering on the same PDFKit pipeline as session rendering. */
static int render_page_png_file(PDFDocument *document, NSString *outputPath,
                                int dpi, size_t pageIndex) {
    NSData *png = nil;
    int status = render_page_png_data(document, pageIndex, dpi, &png);
    if (status != 0 || ![png writeToFile:outputPath atomically:YES]) {
        return status != 0 ? status : -4;
    }
    return 0;
}

int docflow_pdf_render_page(const char *input, const char *output, int dpi,
                            size_t pageIndex) {
    if (input == NULL || output == NULL || dpi < 72 || dpi > 600) {
        return -1;
    }
    @autoreleasepool {
        NSString *inputPath = [NSString stringWithUTF8String:input];
        NSString *outputPath = [NSString stringWithUTF8String:output];
        PDFDocument *document = [[PDFDocument alloc]
            initWithURL:[NSURL fileURLWithPath:inputPath]];
        if (document == nil || document.isLocked) {
            return -2;
        }
        return render_page_png_file(document, outputPath, dpi, pageIndex);
    }
}

int docflow_pdf_from_png(const char *input, const char *output) {
    if (input == NULL || output == NULL) {
        return -1;
    }
    @autoreleasepool {
        NSString *inputPath = [NSString stringWithUTF8String:input];
        NSString *outputPath = [NSString stringWithUTF8String:output];
        NSImage *image = [[NSImage alloc] initWithContentsOfFile:inputPath];
        if (image == nil) {
            return -2;
        }
        NSSize fixtureSize = NSMakeSize(612.0, 792.0);
        NSImage *pageImage = [[NSImage alloc] initWithSize:fixtureSize];
        [pageImage lockFocus];
        [image drawInRect:NSMakeRect(0.0, 0.0, fixtureSize.width, fixtureSize.height)
                 fromRect:NSZeroRect
                operation:NSCompositingOperationCopy
                 fraction:1.0];
        [pageImage unlockFocus];
        PDFPage *page = [[PDFPage alloc] initWithImage:pageImage];
        if (page == nil) {
            return -3;
        }
        PDFDocument *document = [[PDFDocument alloc] init];
        [document insertPage:page atIndex:0];
        return [document writeToURL:[NSURL fileURLWithPath:outputPath]] ? 0 : -4;
    }
}
