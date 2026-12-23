#!/usr/bin/env python3
"""Generate compile/link stubs for missing 2016-era iOS SDKs."""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
from pathlib import Path


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def run(cmd: list[str]) -> None:
    print("+", " ".join(cmd), flush=True)
    subprocess.check_call(cmd)


def sdk_path() -> str:
    return subprocess.check_output(
        ["xcrun", "--sdk", "iphoneos", "--show-sdk-path"], text=True
    ).strip()


def clang_args(sdk: str) -> list[str]:
    return [
        "xcrun",
        "--sdk",
        "iphoneos",
        "clang",
        "-arch",
        "arm64",
        "-isysroot",
        sdk,
        "-miphoneos-version-min=12.0",
        "-fobjc-arc",
        "-fmodules",
    ]


def build_static_lib(sdk: str, sources: list[Path], output: Path, include_dirs: list[Path]) -> None:
    objects = []
    obj_dir = output.parent / (output.stem + "-objs")
    obj_dir.mkdir(parents=True, exist_ok=True)
    for src in sources:
        obj = obj_dir / (src.stem + ".o")
        cmd = clang_args(sdk) + ["-c", str(src), "-o", str(obj)]
        for inc in include_dirs:
            cmd.extend(["-I", str(inc)])
        run(cmd)
        objects.append(str(obj))
    output.parent.mkdir(parents=True, exist_ok=True)
    run(["xcrun", "--sdk", "iphoneos", "libtool", "-static", "-o", str(output), *objects])


def make_framework(sdk: str, framework_dir: Path, name: str, headers: dict[str, str], sources: dict[str, str]) -> None:
    if framework_dir.exists():
        shutil.rmtree(framework_dir)
    headers_dir = framework_dir / "Headers"
    headers_dir.mkdir(parents=True)
    src_dir = framework_dir / "_src"
    src_dir.mkdir()
    for filename, contents in headers.items():
        write(headers_dir / filename, contents)
    src_paths = []
    for filename, contents in sources.items():
        path = src_dir / filename
        write(path, contents)
        src_paths.append(path)
    binary = framework_dir / name
    if src_paths:
        build_static_lib(sdk, src_paths, binary, [headers_dir, framework_dir])
    else:
        empty = src_dir / "empty.m"
        write(empty, "void rbx_stub_%s(void) {}\n" % name.replace(".", "_"))
        build_static_lib(sdk, [empty], binary, [headers_dir])
    write(
        framework_dir / "Info.plist",
        """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>%s</string>
  <key>CFBundleIdentifier</key><string>stub.%s</string>
  <key>CFBundleName</key><string>%s</string>
  <key>CFBundlePackageType</key><string>FMWK</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>CFBundleVersion</key><string>1</string>
</dict>
</plist>
"""
        % (name, name, name),
    )
    shutil.rmtree(src_dir)


CRASHLYTICS_H = r"""
#import <Foundation/Foundation.h>
#define CLS_LOG(__FORMAT__, ...) NSLog([NSString stringWithUTF8String:(__FORMAT__)], ##__VA_ARGS__)
@interface Crashlytics : NSObject
+ (Crashlytics *)startWithAPIKey:(NSString *)apiKey;
+ (Crashlytics *)sharedInstance;
- (void)setObjectValue:(id)value forKey:(NSString *)key;
- (void)setIntValue:(int)value forKey:(NSString *)key;
@end
"""

CRASHLYTICS_M = r"""
#import "Crashlytics.h"
@implementation Crashlytics
+ (Crashlytics *)startWithAPIKey:(NSString *)apiKey { return [self sharedInstance]; }
+ (Crashlytics *)sharedInstance {
    static Crashlytics *instance;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ instance = [Crashlytics new]; });
    return instance;
}
- (void)setObjectValue:(id)value forKey:(NSString *)key {}
- (void)setIntValue:(int)value forKey:(NSString *)key {}
@end
"""

FABRIC_H = r"""
#import <Foundation/Foundation.h>
@interface Fabric : NSObject
+ (instancetype)with:(NSArray *)kits;
@end
"""

FABRIC_M = r"""
#import "Fabric.h"
@implementation Fabric
+ (instancetype)with:(NSArray *)kits { return [Fabric new]; }
@end
"""

ADCOLONY_H = r"""
#import <Foundation/Foundation.h>
@protocol AdColonyAdDelegate <NSObject>
@optional
- (void)onAdColonyAdStartedInZone:(NSString *)zoneID;
- (void)onAdColonyAdAttemptFinished:(BOOL)shown inZone:(NSString *)zoneID;
@end
@interface AdColony : NSObject
+ (void)configureWithAppID:(NSString *)appID zoneIDs:(NSArray *)zoneIDs delegate:(id)delegate logging:(BOOL)logging;
+ (void)playVideoAdForZone:(NSString *)zoneID withDelegate:(id)delegate;
+ (BOOL)videoAdCurrentlyRunning;
+ (void)cancelAd;
@end
"""

ADCOLONY_M = r"""
#import "AdColony.h"
@implementation AdColony
+ (void)configureWithAppID:(NSString *)appID zoneIDs:(NSArray *)zoneIDs delegate:(id)delegate logging:(BOOL)logging {}
+ (void)playVideoAdForZone:(NSString *)zoneID withDelegate:(id)delegate {}
+ (BOOL)videoAdCurrentlyRunning { return NO; }
+ (void)cancelAd {}
@end
"""

GIGYA_H = r"""
#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>
@interface GSResponse : NSObject
@property (nonatomic, copy) NSString *JSONString;
@property (nonatomic, assign) NSInteger errorCode;
@end
@interface GSUser : GSResponse
@end
@interface GSSession : NSObject
@property (nonatomic, readonly) BOOL isValid;
- (instancetype)initWithSessionToken:(NSString *)token secret:(NSString *)secret;
@end
@interface GSRequest : NSObject
+ (instancetype)requestForMethod:(NSString *)method parameters:(NSDictionary *)parameters;
- (void)sendWithResponseHandler:(void (^)(GSResponse *response, NSError *error))handler;
@end
@interface Gigya : NSObject
+ (void)initWithAPIKey:(NSString *)apiKey application:(UIApplication *)application launchOptions:(NSDictionary *)launchOptions;
+ (void)handleDidBecomeActive;
+ (BOOL)handleOpenURL:(NSURL *)url application:(UIApplication *)application sourceApplication:(NSString *)sourceApplication annotation:(id)annotation;
+ (GSSession *)session;
+ (void)setSession:(GSSession *)session;
+ (void)logout;
+ (void)logoutWithCompletionHandler:(void (^)(GSResponse *response, NSError *error))handler;
+ (void)loginToProvider:(NSString *)provider parameters:(NSDictionary *)parameters over:(UIViewController *)controller completionHandler:(void (^)(GSUser *user, NSError *error))handler;
+ (void)addConnectionToProvider:(NSString *)provider parameters:(NSDictionary *)parameters over:(UIViewController *)controller completionHandler:(void (^)(GSUser *user, NSError *error))handler;
+ (void)removeConnectionToProvider:(NSString *)provider completionHandler:(void (^)(GSUser *user, NSError *error))handler;
@end
"""

GIGYA_M = r"""
#import "Gigya.h"
@implementation GSResponse
@end
@implementation GSUser
@end
@implementation GSSession
- (instancetype)initWithSessionToken:(NSString *)token secret:(NSString *)secret { return [super init]; }
- (BOOL)isValid { return NO; }
@end
@implementation GSRequest
+ (instancetype)requestForMethod:(NSString *)method parameters:(NSDictionary *)parameters { return [GSRequest new]; }
- (void)sendWithResponseHandler:(void (^)(GSResponse *response, NSError *error))handler {
    if (handler) handler([GSResponse new], nil);
}
@end
@implementation Gigya
+ (void)initWithAPIKey:(NSString *)apiKey application:(UIApplication *)application launchOptions:(NSDictionary *)launchOptions {}
+ (void)handleDidBecomeActive {}
+ (BOOL)handleOpenURL:(NSURL *)url application:(UIApplication *)application sourceApplication:(NSString *)sourceApplication annotation:(id)annotation { return NO; }
+ (GSSession *)session { return nil; }
+ (void)setSession:(GSSession *)session {}
+ (void)logout {}
+ (void)logoutWithCompletionHandler:(void (^)(GSResponse *response, NSError *error))handler { if (handler) handler(nil, nil); }
+ (void)loginToProvider:(NSString *)provider parameters:(NSDictionary *)parameters over:(UIViewController *)controller completionHandler:(void (^)(GSUser *user, NSError *error))handler { if (handler) handler(nil, nil); }
+ (void)addConnectionToProvider:(NSString *)provider parameters:(NSDictionary *)parameters over:(UIViewController *)controller completionHandler:(void (^)(GSUser *user, NSError *error))handler { if (handler) handler(nil, nil); }
+ (void)removeConnectionToProvider:(NSString *)provider completionHandler:(void (^)(GSUser *user, NSError *error))handler { if (handler) handler(nil, nil); }
@end
"""

FACEBOOK_H = r"""
#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>
@interface FBAppCall : NSObject
+ (BOOL)handleDidBecomeActive;
+ (BOOL)handleOpenURL:(NSURL *)url sourceApplication:(NSString *)sourceApplication fallbackHandler:(void (^)(FBAppCall *call))handler;
@end
@interface FBSettings : NSObject
+ (void)setDefaultAppID:(NSString *)appID;
@end
@interface FBAppEvents : NSObject
+ (void)activateApp;
@end
@interface FBLinkShareParams : NSObject
@property (nonatomic, copy) NSString *name;
@property (nonatomic, copy) NSURL *link;
@property (nonatomic, copy) NSURL *picture;
@end
typedef void (^FBDialogAppCallCompletionHandler)(FBAppCall *call, NSDictionary *results, NSError *error);
@interface FBDialogs : NSObject
+ (BOOL)canPresentOSIntegratedShareDialog;
+ (BOOL)canPresentShareDialogWithParams:(FBLinkShareParams *)params;
+ (FBAppCall *)presentShareDialogWithParams:(FBLinkShareParams *)params
                                clientState:(NSDictionary *)clientState
                                    handler:(FBDialogAppCallCompletionHandler)handler;
@end
"""

FACEBOOK_M = r"""
#import "FacebookSDK.h"
@implementation FBAppCall
+ (BOOL)handleDidBecomeActive { return NO; }
+ (BOOL)handleOpenURL:(NSURL *)url sourceApplication:(NSString *)sourceApplication fallbackHandler:(void (^)(FBAppCall *call))handler { return NO; }
@end
@implementation FBSettings
+ (void)setDefaultAppID:(NSString *)appID {}
@end
@implementation FBAppEvents
+ (void)activateApp {}
@end
@implementation FBLinkShareParams
@end
@implementation FBDialogs
+ (BOOL)canPresentOSIntegratedShareDialog { return NO; }
+ (BOOL)canPresentShareDialogWithParams:(FBLinkShareParams *)params { return NO; }
+ (FBAppCall *)presentShareDialogWithParams:(FBLinkShareParams *)params
                                clientState:(NSDictionary *)clientState
                                    handler:(FBDialogAppCallCompletionHandler)handler {
    if (handler) handler(nil, nil, nil);
    return nil;
}
@end
"""

BOLTS_H = r"""
#import <Foundation/Foundation.h>
@interface BFURL : NSObject
+ (instancetype)URLWithInboundURL:(NSURL *)url sourceApplication:(NSString *)sourceApplication;
- (NSDictionary *)appLinkData;
- (NSURL *)targetURL;
@end
@interface Bolts : NSObject
@end
"""

BOLTS_M = r"""
#import "Bolts.h"
@implementation BFURL
+ (instancetype)URLWithInboundURL:(NSURL *)url sourceApplication:(NSString *)sourceApplication { return [BFURL new]; }
- (NSDictionary *)appLinkData { return nil; }
- (NSURL *)targetURL { return nil; }
@end
@implementation Bolts
@end
"""

GOOGLEPLUS_H = r"""
#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>

@class GTMOAuth2Authentication;

@protocol GPPSignInDelegate <NSObject>
- (void)finishedWithAuth:(GTMOAuth2Authentication *)auth error:(NSError *)error;
@end

@protocol GPPShareDelegate <NSObject>
- (void)finishedSharing:(BOOL)shared;
@end

@protocol GPPNativeShareBuilder <NSObject>
- (id<GPPNativeShareBuilder>)setPrefillText:(NSString *)text;
- (id<GPPNativeShareBuilder>)setURLToShare:(NSURL *)url;
- (id<GPPNativeShareBuilder>)attachImage:(UIImage *)image;
- (id<GPPNativeShareBuilder>)setContentDeepLinkID:(NSString *)deepLinkID;
- (BOOL)open;
@end

@interface GPPURLHandler : NSObject
+ (BOOL)handleURL:(NSURL *)url sourceApplication:(NSString *)sourceApplication annotation:(id)annotation;
@end

@interface GPPSignIn : NSObject
@property(nonatomic, copy) NSString *clientID;
@property(nonatomic, assign) BOOL shouldFetchGooglePlusUser;
@property(nonatomic, weak) id<GPPSignInDelegate> delegate;
@property(nonatomic, copy) NSArray *scopes;
+ (GPPSignIn *)sharedInstance;
- (BOOL)trySilentAuthentication;
- (void)authenticate;
@end

@interface GPPShare : NSObject
@property(nonatomic, weak) id<GPPShareDelegate> delegate;
+ (GPPShare *)sharedInstance;
- (id<GPPNativeShareBuilder>)nativeShareDialog;
@end

@interface GooglePlus : NSObject
@end
"""

GOOGLEPLUS_M = r"""
#import "GooglePlus.h"

@interface GPPNativeShareBuilderStub : NSObject <GPPNativeShareBuilder>
@end
@implementation GPPNativeShareBuilderStub
- (id<GPPNativeShareBuilder>)setPrefillText:(NSString *)text { return self; }
- (id<GPPNativeShareBuilder>)setURLToShare:(NSURL *)url { return self; }
- (id<GPPNativeShareBuilder>)attachImage:(UIImage *)image { return self; }
- (id<GPPNativeShareBuilder>)setContentDeepLinkID:(NSString *)deepLinkID { return self; }
- (BOOL)open { return NO; }
@end

@implementation GPPURLHandler
+ (BOOL)handleURL:(NSURL *)url sourceApplication:(NSString *)sourceApplication annotation:(id)annotation { return NO; }
@end

@implementation GPPSignIn
+ (GPPSignIn *)sharedInstance {
    static GPPSignIn *instance;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ instance = [GPPSignIn new]; });
    return instance;
}
- (BOOL)trySilentAuthentication { return NO; }
- (void)authenticate {}
@end

@implementation GPPShare
+ (GPPShare *)sharedInstance {
    static GPPShare *instance;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ instance = [GPPShare new]; });
    return instance;
}
- (id<GPPNativeShareBuilder>)nativeShareDialog { return [GPPNativeShareBuilderStub new]; }
@end

@implementation GooglePlus
@end
"""

GOOGLE_OPEN_SOURCE_H = r"""
#import <Foundation/Foundation.h>
extern NSString * const kGTLAuthScopePlusLogin;
@interface GTMOAuth2Authentication : NSObject
@end
@interface GoogleOpenSource : NSObject
@end
"""

GOOGLE_OPEN_SOURCE_M = r"""
#import "GoogleOpenSource.h"
NSString * const kGTLAuthScopePlusLogin = @"https://www.googleapis.com/auth/plus.login";
@implementation GTMOAuth2Authentication
@end
@implementation GoogleOpenSource
@end
"""

MAT_H = r"""
#import <Foundation/Foundation.h>
@interface MobileAppTracker : NSObject
+ (void)initializeWithMATAdvertiserId:(NSString *)aid MATConversionKey:(NSString *)key;
+ (void)setAppleAdvertisingIdentifier:(NSUUID *)adId advertisingTrackingEnabled:(BOOL)enabled;
+ (void)setExistingUser:(BOOL)existing;
+ (void)measureSession;
+ (void)applicationDidOpenURL:(NSString *)url sourceApplication:(NSString *)sourceApplication;
@end
"""

MAT_M = r"""
#import "MobileAppTracker.h"
@implementation MobileAppTracker
+ (void)initializeWithMATAdvertiserId:(NSString *)aid MATConversionKey:(NSString *)key {}
+ (void)setAppleAdvertisingIdentifier:(NSUUID *)adId advertisingTrackingEnabled:(BOOL)enabled {}
+ (void)setExistingUser:(BOOL)existing {}
+ (void)measureSession {}
+ (void)applicationDidOpenURL:(NSString *)url sourceApplication:(NSString *)sourceApplication {}
@end
"""

FBSDK_STUB_H = r"""
#import <Foundation/Foundation.h>
@interface FBSDKStub : NSObject
@end
"""

FBSDK_STUB_M = r"""
#import "%s.h"
@implementation FBSDKStub
@end
"""

GAI_HEADERS = {
    "GAI.h": r"""
#import <Foundation/Foundation.h>
#import "GAITracker.h"
@interface GAI : NSObject
@property (nonatomic, assign) NSTimeInterval dispatchInterval;
+ (GAI *)sharedInstance;
- (id<GAITracker>)trackerWithTrackingId:(NSString *)trackingId;
- (id<GAITracker>)defaultTracker;
@end
""",
    "GAITracker.h": r"""
#import <Foundation/Foundation.h>
@protocol GAITracker <NSObject>
- (void)set:(NSString *)parameterName value:(NSString *)value;
- (void)send:(NSDictionary *)parameters;
@end
""",
    "GAIFields.h": r"""
#import <Foundation/Foundation.h>
extern NSString *const kGAISampleRate;
extern NSString *const kGAIScreenName;
""",
    "GAILogger.h": r"""
#import <Foundation/Foundation.h>
@protocol GAILogger <NSObject>
@end
""",
    "GAITrackedViewController.h": r"""
#import <UIKit/UIKit.h>
@interface GAITrackedViewController : UIViewController
@end
""",
    "GAIDictionaryBuilder.h": r"""
#import <Foundation/Foundation.h>
@interface GAIDictionaryBuilder : NSObject
+ (instancetype)createAppView;
+ (instancetype)createEventWithCategory:(NSString *)category action:(NSString *)action label:(NSString *)label value:(NSNumber *)value;
- (NSDictionary *)build;
@end
""",
}

GAI_SOURCES = {
    "GAI.m": r"""
#import "GAI.h"
#import "GAIFields.h"
NSString *const kGAISampleRate = @"sampleRate";
NSString *const kGAIScreenName = @"screenName";
@interface GAITrackerImpl : NSObject <GAITracker>
@end
@implementation GAITrackerImpl
- (void)set:(NSString *)parameterName value:(NSString *)value {}
- (void)send:(NSDictionary *)parameters {}
@end
@implementation GAI
+ (GAI *)sharedInstance {
    static GAI *instance;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ instance = [GAI new]; });
    return instance;
}
- (id<GAITracker>)trackerWithTrackingId:(NSString *)trackingId { return [self defaultTracker]; }
- (id<GAITracker>)defaultTracker {
    static GAITrackerImpl *tracker;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ tracker = [GAITrackerImpl new]; });
    return tracker;
}
@end
""",
    "GAITrackedViewController.m": r"""
#import "GAITrackedViewController.h"
@implementation GAITrackedViewController
@end
""",
    "GAIDictionaryBuilder.m": r"""
#import "GAIDictionaryBuilder.h"
@implementation GAIDictionaryBuilder
+ (instancetype)createAppView { return [GAIDictionaryBuilder new]; }
+ (instancetype)createEventWithCategory:(NSString *)category action:(NSString *)action label:(NSString *)label value:(NSNumber *)value { return [GAIDictionaryBuilder new]; }
- (NSDictionary *)build { return @{}; }
@end
""",
}


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: generate_ios_sdk_stubs.py CONTRIB_PATH", file=sys.stderr)
        return 2
    contrib = Path(sys.argv[1])
    sdk = sdk_path()

    make_framework(sdk, contrib / "iOS/Crashlytics/Crashlytics.framework", "Crashlytics",
                   {"Crashlytics.h": CRASHLYTICS_H}, {"Crashlytics.m": CRASHLYTICS_M})
    make_framework(sdk, contrib / "iOS/Crashlytics/Fabric.framework", "Fabric",
                   {"Fabric.h": FABRIC_H}, {"Fabric.m": FABRIC_M})
    make_framework(sdk, contrib / "iOS/AdColony/2.6.0/AdColony.framework", "AdColony",
                   {"AdColony.h": ADCOLONY_H}, {"AdColony.m": ADCOLONY_M})
    make_framework(sdk, contrib / "iOS/Gigya/Gigya_3.4.2/GigyaSDK.framework", "GigyaSDK",
                   {"Gigya.h": GIGYA_H}, {"Gigya.m": GIGYA_M})
    make_framework(sdk, contrib / "iOS/FacebookSDK/FacebookSDK.framework", "FacebookSDK",
                   {"FacebookSDK.h": FACEBOOK_H}, {"FacebookSDK.m": FACEBOOK_M})
    make_framework(sdk, contrib / "iOS/FacebookSDK/FBAudienceNetwork.framework", "FBAudienceNetwork",
                   {"FBAudienceNetwork.h": FBSDK_STUB_H}, {"FBAudienceNetwork.m": FBSDK_STUB_M % "FBAudienceNetwork"})
    make_framework(sdk, contrib / "iOS/FacebookSDK/FBSDKCoreKit.framework", "FBSDKCoreKit",
                   {"FBSDKCoreKit.h": FBSDK_STUB_H}, {"FBSDKCoreKit.m": FBSDK_STUB_M % "FBSDKCoreKit"})
    make_framework(sdk, contrib / "iOS/FacebookSDK/FBSDKLoginKit.framework", "FBSDKLoginKit",
                   {"FBSDKLoginKit.h": FBSDK_STUB_H}, {"FBSDKLoginKit.m": FBSDK_STUB_M % "FBSDKLoginKit"})
    make_framework(sdk, contrib / "iOS/FacebookSDK/FBSDKShareKit.framework", "FBSDKShareKit",
                   {"FBSDKShareKit.h": FBSDK_STUB_H}, {"FBSDKShareKit.m": FBSDK_STUB_M % "FBSDKShareKit"})
    make_framework(sdk, contrib / "iOS/Bolts/1.1.4/Bolts.framework", "Bolts",
                   {"Bolts.h": BOLTS_H}, {"Bolts.m": BOLTS_M})
    make_framework(sdk, contrib / "iOS/GooglePlus/1.7.1/GooglePlus.framework", "GooglePlus",
                   {"GooglePlus.h": GOOGLEPLUS_H}, {"GooglePlus.m": GOOGLEPLUS_M})
    make_framework(sdk, contrib / "iOS/GooglePlus/1.7.1/GoogleOpenSource.framework", "GoogleOpenSource",
                   {"GoogleOpenSource.h": GOOGLE_OPEN_SOURCE_H}, {"GoogleOpenSource.m": GOOGLE_OPEN_SOURCE_M})
    make_framework(sdk, contrib / "iOS/MobileAppTracking-ios/MobileAppTracker.framework", "MobileAppTracker",
                   {"MobileAppTracker.h": MAT_H}, {"MobileAppTracker.m": MAT_M})

    bundle = contrib / "iOS/GooglePlus/1.7.1/GooglePlus.bundle"
    bundle.mkdir(parents=True, exist_ok=True)
    write(bundle / "Info.plist", """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>stub.GooglePlus</string></dict></plist>
""")

    ga_root = contrib / "iOS/GoogleAnalyticsSDK/GoogleAnalyticsServicesiOS_3.08"
    ga_lib = ga_root / "GoogleAnalytics/Library"
    for name, contents in GAI_HEADERS.items():
        write(ga_lib / name, contents)
    src_dir = ga_root / "_src"
    src_paths = []
    for name, contents in GAI_SOURCES.items():
        path = src_dir / name
        write(path, contents)
        src_paths.append(path)
    build_static_lib(sdk, src_paths, ga_root / "libGoogleAnalyticsServices.a", [ga_lib])
    empty = src_dir / "adid.m"
    write(empty, "void rbx_stub_adid(void) {}\n")
    build_static_lib(sdk, [empty], ga_root / "libAdIdAccess.a", [ga_lib])
    shutil.rmtree(src_dir)

    flurry = contrib / "iOS/Flurry/Flurry-iOS-4.2.3/Flurry"
    write(flurry / "Flurry.h", '#import <UIKit/UIKit.h>\n@interface Flurry : NSObject\n+ (void)startSession:(NSString *)apiKey;\n+ (void)logEvent:(NSString *)eventName;\n@end\n')
    print("SDK stubs generated under", contrib)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
