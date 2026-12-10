// Core ML's C-compatible boundary. Tensors are copied using their advertised strides.
#import <CoreML/CoreML.h>
#import <Foundation/Foundation.h>
#include <stdio.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/file.h>
#include <unistd.h>

@interface AutolightStemModel : NSObject
@property(nonatomic, strong) MLModel *model;
@property(nonatomic, strong) NSURL *temporary;
@end
@implementation AutolightStemModel
- (void)dealloc { if (_temporary) [[NSFileManager defaultManager] removeItemAtURL:_temporary error:nil]; }
@end

static void fail(char *message, const char *text) { snprintf(message, 1024, "%s", text); }
typedef struct {NSUInteger rank,shape[8],stride[8];} Layout;
static Layout layout(MLMultiArray *array) {
    Layout result={.rank=array.shape.count};
    for (NSUInteger i=0;i<result.rank;++i) {result.shape[i]=array.shape[i].unsignedIntegerValue;result.stride[i]=array.strides[i].unsignedIntegerValue;}
    return result;
}
static NSUInteger offset(Layout layout, NSUInteger index) {
    NSUInteger result=0;
    for (NSInteger axis=layout.rank-1;axis>=0;--axis) {
        result+=(index%layout.shape[axis])*layout.stride[axis];
        index/=layout.shape[axis];
    }
    return result;
}
static int copy_output(MLMultiArray *array, float *dest, size_t count, char *message) {
    MLMultiArrayDataType type=array.dataType;
    if (!array || count!=(size_t)array.count || (type!=MLMultiArrayDataTypeFloat16 && type!=MLMultiArrayDataTypeFloat32)) {
        fail(message,"Unexpected model output shape or type"); return 0;
    }
    if (array.shape.count>8) {fail(message,"Unsupported tensor rank");return 0;}
    // One scoped access synchronizes storage once; advertised strides still apply.
    [array getBytesWithHandler:^(const void *data, NSInteger size) {
        Layout strides=layout(array);
        for (size_t i=0;i<count;++i) {
            NSUInteger at=offset(strides,i);
            dest[i]=type==MLMultiArrayDataTypeFloat16?(float)((const __fp16 *)data)[at]:((const float *)data)[at];
        }
    }];
    return 1;
}
typedef int (*Checkpoint)(void *);
static int proceed(Checkpoint check, void *context, char *message) {
    if (!check || check(context)) return 1;
    fail(message,"Stem separation cancelled"); return 0;
}
static void *open_locked_model(NSURL *source, NSURL *cached, char *message, Checkpoint check, void *context) {
    @autoreleasepool {
        if (!proceed(check,context,message)) return NULL;
        NSError *error=nil;
        MLModelConfiguration *configuration=[MLModelConfiguration new];
        configuration.computeUnits=MLComputeUnitsCPUAndGPU;
        NSFileManager *files=[NSFileManager defaultManager];
        MLModel *model=nil;
        if (cached && [files fileExistsAtPath:cached.path])
            model=[MLModel modelWithContentsOfURL:cached configuration:configuration error:&error];
        NSURL *temporary=nil;
        if (!model) {
            if (!proceed(check,context,message)) return NULL;
            // Deleted or incompatible entries are disposable; originals are verified by Rust.
            if (cached) [files removeItemAtURL:cached error:nil];
            temporary=[MLModel compileModelAtURL:source error:&error];
            if (!temporary) { fail(message,error.localizedDescription.UTF8String); return NULL; }
            if (cached) {
                if ([files moveItemAtURL:temporary toURL:cached error:nil]) {
                    temporary=nil;
                }
            }
            // An unwritable cache must not prevent separation. Only private temporary
            // compilations are deleted when their session closes.
            if (!proceed(check,context,message)) {
                if (temporary) [files removeItemAtURL:temporary error:nil];
                return NULL;
            }
            if (!model) model=[MLModel modelWithContentsOfURL:temporary ?: cached configuration:configuration error:&error];
        }
        if (!model) {
            if (temporary) [files removeItemAtURL:temporary error:nil];
            fail(message,error.localizedDescription.UTF8String); return NULL;
        }
        if (!proceed(check,context,message)) {
            if (temporary) [files removeItemAtURL:temporary error:nil];
            return NULL;
        }
        AutolightStemModel *session=[AutolightStemModel new];
        session.model=model; session.temporary=temporary;
        return (__bridge_retained void *)session;
    }
}
static void *open_cached_model(NSURL *source, NSURL *cached, char *message, Checkpoint check, void *context) {
    if (!proceed(check,context,message)) return NULL;
    NSFileManager *files=[NSFileManager defaultManager];
    int lock=-1;
    if (cached) {
        [files createDirectoryAtURL:cached.URLByDeletingLastPathComponent withIntermediateDirectories:YES attributes:nil error:nil];
        // Keep the sibling lock stable even when replacing an invalid cache entry.
        lock=open([cached.path stringByAppendingString:@".lock"].fileSystemRepresentation,O_CREAT|O_RDWR|O_CLOEXEC,0600);
        if (lock>=0) {
            int status;
            while ((status=flock(lock,LOCK_EX|LOCK_NB))<0 && (errno==EINTR || errno==EWOULDBLOCK || errno==EAGAIN)) {
                if (!proceed(check,context,message)) { close(lock); return NULL; }
                usleep(20000);
            }
            if (status<0) { close(lock); lock=-1; }
        }
        if (lock<0) cached=nil;
    }
    @try { return open_locked_model(source,cached,message,check,context); }
    @finally { if (lock>=0) { flock(lock,LOCK_UN); close(lock); } }
}
void *autolight_stem_open(const char *path, const char *identity, char *message, Checkpoint check, void *context) {
    @autoreleasepool {
        NSURL *root=[[NSFileManager defaultManager] URLForDirectory:NSCachesDirectory inDomain:NSUserDomainMask appropriateForURL:nil create:YES error:nil];
        NSOperatingSystemVersion os=[NSProcessInfo processInfo].operatingSystemVersion;
        NSString *key=[NSString stringWithFormat:@"v1-%ld.%ld.%ld-%s.mlmodelc",os.majorVersion,os.minorVersion,os.patchVersion,identity];
        NSURL *cached=[[root URLByAppendingPathComponent:@"Autolight/StemModels" isDirectory:YES] URLByAppendingPathComponent:key isDirectory:YES];
        return open_cached_model([NSURL fileURLWithPath:@(path)],cached,message,check,context);
    }
}
void autolight_stem_close(void *session) { @autoreleasepool { CFRelease(session); } }
int autolight_stem_predict(void *pointer, const float *spectrum, size_t spectrum_count,
                          const float *waveform, size_t waveform_count,
                          float *output, size_t output_count, float *time, size_t time_count, char *message) {
    @autoreleasepool {
        AutolightStemModel *session=(__bridge AutolightStemModel *)pointer;
        NSError *error=nil;
        NSMutableDictionary *inputs=[NSMutableDictionary new];
        for (NSString *name in session.model.modelDescription.inputDescriptionsByName) {
            MLFeatureDescription *description=session.model.modelDescription.inputDescriptionsByName[name];
            MLMultiArray *array=[[MLMultiArray alloc] initWithShape:description.multiArrayConstraint.shape dataType:MLMultiArrayDataTypeFloat32 error:&error];
            if (!array) {fail(message,error.localizedDescription.UTF8String); return 0;}
            BOOL isWave=[name isEqualToString:@"waveform"];
            size_t count=isWave?waveform_count:spectrum_count;
            const float *source=isWave?waveform:spectrum;
            if (count!=(size_t)array.count) {fail(message,"Unexpected model input shape"); return 0;}
            if (array.shape.count>8) {fail(message,"Unsupported tensor rank");return 0;}
            Layout strides=layout(array);
            float *data=array.dataPointer;
            for (size_t i=0;i<count;++i) data[offset(strides,i)]=source[i];
            inputs[name]=[MLFeatureValue featureValueWithMultiArray:array];
        }
        MLDictionaryFeatureProvider *provider=[[MLDictionaryFeatureProvider alloc] initWithDictionary:inputs error:&error];
        if (!provider) {fail(message,error.localizedDescription.UTF8String); return 0;}
        id<MLFeatureProvider> prediction=[session.model predictionFromFeatures:provider error:&error];
        if (!prediction) {fail(message,error.localizedDescription.UTF8String); return 0;}
        BOOL foundSpectrum=NO, foundTime=(time_count==0);
        for (NSString *name in prediction.featureNames) {
            MLMultiArray *array=[prediction featureValueForName:name].multiArrayValue;
            BOOL isTime=(array.shape.count==4 && time_count>0);
            size_t count=isTime?time_count:output_count;
            float *dest=isTime?time:output;
            if (!copy_output(array,dest,count,message)) return 0;
            if (isTime) foundTime=YES; else foundSpectrum=YES;
        }
        if (!foundSpectrum || !foundTime) {fail(message,"Missing model output"); return 0;}
        return 1;
    }
}
