#import <CoreGraphics/CoreGraphics.h>
#import <CoreText/CoreText.h>
#import <Foundation/Foundation.h>
#import <ImageIO/ImageIO.h>
#import <Vision/Vision.h>

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <algorithm>
#include <filesystem>
#include <iomanip>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>
#include <unistd.h>

#ifdef fract1
#undef fract1
#endif
#include <allheaders.h>
#include <tesseract/capi.h>

namespace fs = std::filesystem;
using Clock = std::chrono::steady_clock;

struct Sample {
  std::string code;
  fs::path path;
};

struct Score {
  std::string name;
  int correct = 0;
  int misses = 0;
  int wrong = 0;
  double total_ms = 0;
  std::vector<double> timings;
};

static std::string strictCode(std::string value) {
  std::string result;
  for (unsigned char c : value) {
    if (c == ' ' || c == '\t' || c == '\r' || c == '\n' || c == '\f' || c == '\v') continue;
    if (c >= 'a' && c <= 'z') c = static_cast<unsigned char>(c - 'a' + 'A');
    result.push_back(static_cast<char>(c));
  }
  return result;
}

static std::string shellQuote(const std::string &value) {
  std::string result = "'";
  for (char c : value) {
    if (c == '\'') result += "'\\''";
    else result += c;
  }
  return result + "'";
}

static std::string runCli(const fs::path &image) {
  std::string command = "tesseract " + shellQuote(image.string()) +
                        " stdout --psm 7 -l eng 2>/dev/null";
  FILE *pipe = popen(command.c_str(), "r");
  if (!pipe) return {};
  std::string output;
  char buffer[512];
  while (fgets(buffer, sizeof(buffer), pipe)) output += buffer;
  pclose(pipe);
  return output;
}

static void savePng(CGContextRef context, size_t width, size_t height,
                    const fs::path &path) {
  CGImageRef image = CGBitmapContextCreateImage(context);
  if (!image) throw std::runtime_error("Core Graphics did not create image");
  CFStringRef pathString = CFStringCreateWithCString(nullptr, path.c_str(), kCFStringEncodingUTF8);
  CFURLRef url = CFURLCreateWithFileSystemPath(nullptr, pathString, kCFURLPOSIXPathStyle, false);
  CGImageDestinationRef destination = CGImageDestinationCreateWithURL(url, CFSTR("public.png"), 1, nullptr);
  if (!destination) {
    throw std::runtime_error("Core Graphics did not write PNG");
  }
  CGImageDestinationAddImage(destination, image, nullptr);
  if (!CGImageDestinationFinalize(destination)) throw std::runtime_error("Core Graphics did not write PNG");
  CFRelease(destination);
  CFRelease(url);
  CFRelease(pathString);
  CGImageRelease(image);
}

static void generateImage(const std::string &code, const fs::path &path, double fontSize) {
  constexpr size_t width = 1800;
  constexpr size_t height = 220;
  CGColorSpaceRef colorSpace = CGColorSpaceCreateDeviceRGB();
  CGContextRef context = CGBitmapContextCreate(nullptr, width, height, 8, width * 4,
                                                colorSpace, kCGImageAlphaPremultipliedLast);
  if (!context) throw std::runtime_error("Core Graphics did not create bitmap");
  CGContextSetRGBFillColor(context, 1, 1, 1, 1);
  CGContextFillRect(context, CGRectMake(0, 0, width, height));

  CFStringRef fontName = CFSTR("Helvetica-Bold");
  CTFontRef font = CTFontCreateWithName(fontName, fontSize, nullptr);
  CFStringRef text = CFStringCreateWithCString(nullptr, code.c_str(), kCFStringEncodingASCII);
  CFMutableAttributedStringRef attributed = CFAttributedStringCreateMutable(nullptr, 0);
  CFAttributedStringReplaceString(attributed, CFRangeMake(0, 0), text);
  CFAttributedStringSetAttribute(attributed, CFRangeMake(0, code.size()), kCTFontAttributeName, font);
  CGColorRef black = CGColorCreateGenericRGB(0, 0, 0, 1);
  CFAttributedStringSetAttribute(attributed, CFRangeMake(0, code.size()), kCTForegroundColorAttributeName, black);
  CTLineRef line = CTLineCreateWithAttributedString(attributed);
  CGContextSetTextPosition(context, 46, 78);
  CTLineDraw(line, context);
  savePng(context, width, height, path);

  CGColorRelease(black);
  CFRelease(line);
  CFRelease(attributed);
  CFRelease(text);
  CFRelease(font);
  CGContextRelease(context);
  CGColorSpaceRelease(colorSpace);
}

static std::string visionRead(const fs::path &path, bool cpuOnly) {
  NSString *filename = [NSString stringWithUTF8String:path.c_str()];
  NSURL *url = [NSURL fileURLWithPath:filename];
  VNRecognizeTextRequest *request = [[VNRecognizeTextRequest alloc] init];
  request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
  request.recognitionLanguages = @[ @"en-US" ];
  request.usesLanguageCorrection = NO;
  request.usesCPUOnly = cpuOnly;
  VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithURL:url options:@{}];
  NSError *error = nil;
  if (![handler performRequests:@[ request ] error:&error]) {
    if (error) std::cerr << "vision_error=" << error.localizedDescription.UTF8String << "\n";
    return {};
  }

  std::string output;
  for (VNRecognizedTextObservation *observation in request.results) {
    VNRecognizedText *candidate = [[observation topCandidates:1] firstObject];
    if (candidate) {
      if (!output.empty()) output += "\n";
      output += candidate.string.UTF8String;
    }
  }
  return output;
}

static void addResult(Score &score, const std::string &expected, const std::string &actual,
                     double milliseconds) {
  score.total_ms += milliseconds;
  score.timings.push_back(milliseconds);
  std::string candidate = strictCode(actual);
  if (candidate.empty()) ++score.misses;
  else if (candidate == expected) ++score.correct;
  else ++score.wrong;
}

static double percentile(std::vector<double> values, double fraction) {
  std::sort(values.begin(), values.end());
  if (values.empty()) return 0;
  size_t index = static_cast<size_t>(fraction * (values.size() - 1));
  return values[index];
}

static void runVision(Score &score, const std::vector<Sample> &samples, bool cpuOnly, int rounds) {
  for (int round = 0; round < rounds; ++round) {
    for (const Sample &sample : samples) {
      auto started = Clock::now();
      std::string actual = visionRead(sample.path, cpuOnly);
      auto ended = Clock::now();
      addResult(score, sample.code, actual,
                std::chrono::duration<double, std::milli>(ended - started).count());
    }
  }
}

static void runPersistentTesseract(Score &score, const std::vector<Sample> &samples, int rounds) {
  TessBaseAPI *api = TessBaseAPICreate();
  if (!api || TessBaseAPIInit3(api, nullptr, "eng") != 0) {
    if (api) TessBaseAPIDelete(api);
    throw std::runtime_error("Tesseract C API could not initialize eng");
  }
  TessBaseAPISetPageSegMode(api, tesseract::PSM_SINGLE_BLOCK);
  for (int round = 0; round < rounds; ++round) {
    for (const Sample &sample : samples) {
      auto started = Clock::now();
      TessBaseAPIClearAdaptiveClassifier(api);
      Pix *pix = pixRead(sample.path.c_str());
      std::string actual;
      if (pix) {
        TessBaseAPISetImage2(api, pix);
        char *text = TessBaseAPIGetUTF8Text(api);
        if (text) {
          actual = text;
          TessDeleteText(text);
        }
        pixDestroy(&pix);
      }
      auto ended = Clock::now();
      addResult(score, sample.code, actual,
                std::chrono::duration<double, std::milli>(ended - started).count());
    }
  }
  TessBaseAPIEnd(api);
  TessBaseAPIDelete(api);
}

static void runCliScore(Score &score, const std::vector<Sample> &samples, int rounds) {
  for (int round = 0; round < rounds; ++round) {
    for (const Sample &sample : samples) {
      auto started = Clock::now();
      std::string actual = runCli(sample.path);
      auto ended = Clock::now();
      addResult(score, sample.code, actual,
                std::chrono::duration<double, std::milli>(ended - started).count());
    }
  }
}

static void printScore(const Score &score, size_t totalCases) {
  double count = static_cast<double>(score.timings.size());
  std::cout << score.name << "\tcases=" << totalCases << "\tcorrect=" << score.correct
            << "\tmiss=" << score.misses << "\twrong=" << score.wrong
            << "\tmean_ms=" << std::fixed << std::setprecision(2) << score.total_ms / count
            << "\tp50_ms=" << percentile(score.timings, 0.50)
            << "\tp95_ms=" << percentile(score.timings, 0.95) << "\n";
}

int main(int argc, char **argv) {
  @autoreleasepool {
    int rounds = argc > 1 ? std::atoi(argv[1]) : 3;
    if (rounds < 1 || rounds > 100) {
      std::cerr << "rounds must be 1..100\n";
      return 2;
    }
    fs::path root = fs::temp_directory_path() / ("docflow-ocr-lab-" + std::to_string(getpid()));
    fs::create_directories(root);
    const std::vector<std::pair<std::string, double>> cases = {
        {"AZE-SUN-INT-QMS-RFI-MEC-0001", 54}, {"AZE-SUN-INT-QMS-RFI-CIV-0123", 54},
        {"AZE-SUN-INT-QMS-RFI-ELE-0456", 54}, {"AZE-SUN-INT-QMS-RFI-PRC-0789", 54},
        {"AZE-SUN-INT-QMS-RFI-MEC-1000", 46}, {"AZE-SUN-INT-QMS-RFI-CIV-2001", 46},
        {"AZE-SUN-INT-QMS-RFI-ELE-3002", 46}, {"AZE-SUN-INT-QMS-RFI-PRC-4003", 46},
    };
    std::vector<Sample> samples;
    for (size_t i = 0; i < cases.size(); ++i) {
      fs::path path = root / ("header-" + std::to_string(i) + ".png");
      generateImage(cases[i].first, path, cases[i].second);
      samples.push_back({cases[i].first, path});
    }

    std::cout << "generated=" << samples.size() << " rounds=" << rounds
              << " total_cases=" << samples.size() * static_cast<size_t>(rounds) << "\n";
    std::cout << "comparison=uppercase plus ASCII-whitespace removal only; full code equality; no fuzzy repair\n";
    Score persistent{"tesseract-c-api-persistent-reset"};
    Score cli{"tesseract-cli-per-call"};
    Score visionCpu{"vision-cpu-only"};
    Score visionDefault{"vision-default"};
    runPersistentTesseract(persistent, samples, rounds);
    runCliScore(cli, samples, rounds);
    runVision(visionCpu, samples, true, rounds);
    runVision(visionDefault, samples, false, rounds);
    size_t totalCases = samples.size() * static_cast<size_t>(rounds);
    printScore(persistent, totalCases);
    printScore(cli, totalCases);
    printScore(visionCpu, totalCases);
    printScore(visionDefault, totalCases);
    fs::remove_all(root);
  }
  return 0;
}
