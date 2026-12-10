#include "../stem_coreml.m"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

// Real arrays with counted accessors catch accidentally moving Objective-C
// property access back into the scalar loop.
@interface CountedArray : MLMultiArray
@property NSUInteger typeReads, pointerReads, byteReads;
@end
@implementation CountedArray
- (MLMultiArrayDataType)dataType { self.typeReads++; return super.dataType; }
- (void *)dataPointer { self.pointerReads++; return super.dataPointer; }
- (void)getBytesWithHandler:(void (NS_NOESCAPE ^)(const void *, NSInteger))handler {
    self.byteReads++;
    [super getBytesWithHandler:handler];
}
@end

static void check(NSArray<NSNumber *> *shape, NSArray<NSNumber *> *strides,
                  const NSUInteger *positions, NSUInteger count, MLMultiArrayDataType type) {
    const float expected[] = {
        0.0f, -0.0f, 1.0f, -1.0f, 0.5f, -0.5f,
        2.0f, -2.0f, 65504.0f, -65504.0f, 0.00006103515625f, 0.000000059604644775390625f,
        3.0f, 4.0f, 5.0f, 6.0f, 7.0f, 8.0f,
        9.0f, 10.0f, 11.0f, 12.0f, 13.0f, 14.0f,
    };
    const NSUInteger capacity = 80;
    void *storage = calloc(capacity, type == MLMultiArrayDataTypeFloat16 ? sizeof(__fp16) : sizeof(float));
    assert(storage);
    for (NSUInteger i = 0; i < capacity; ++i) {
        if (type == MLMultiArrayDataTypeFloat16) ((__fp16 *)storage)[i] = -999.0f;
        else ((float *)storage)[i] = -999.0f;
    }
    for (NSUInteger i = 0; i < count; ++i) {
        if (type == MLMultiArrayDataTypeFloat16) ((__fp16 *)storage)[positions[i]] = expected[i];
        else ((float *)storage)[positions[i]] = expected[i];
    }
    NSError *error = nil;
    CountedArray *array = [[CountedArray alloc] initWithDataPointer:storage shape:shape dataType:type
                                                         strides:strides deallocator:^(void *p) { free(p); } error:&error];
    assert(array && !error);
    array.typeReads = array.pointerReads = array.byteReads = 0;
    float actual[24];
    char message[1024] = {0};
    assert(copy_output(array, actual, count, message));
    assert(memcmp(expected, actual, count * sizeof(float)) == 0);
    assert(array.typeReads <= 4 && array.pointerReads <= 4);
    assert(array.byteReads == 1);
}

int main(void) {
    @autoreleasepool {
        const NSUInteger contiguous[] = {0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23};
        const NSUInteger padded4[] = {0,2,4,7,9,11,16,18,20,23,25,27};
        const NSUInteger padded5[] = {0,2,4,7,9,11,17,19,21,24,26,28,40,42,44,47,49,51,57,59,61,64,66,68};
        for (NSUInteger half = 0; half < 2; ++half) {
            MLMultiArrayDataType type = half ? MLMultiArrayDataTypeFloat16 : MLMultiArrayDataTypeFloat32;
            check(@[@1,@2,@2,@3], @[@12,@6,@3,@1], contiguous, 12, type);
            check(@[@1,@2,@2,@3], @[@32,@16,@7,@2], padded4, 12, type);
            check(@[@1,@2,@2,@2,@3], @[@24,@12,@6,@3,@1], contiguous, 24, type);
            check(@[@1,@2,@2,@2,@3], @[@80,@40,@17,@7,@2], padded5, 24, type);
        }
        MLMultiArray *good = [[MLMultiArray alloc] initWithShape:@[@1] dataType:MLMultiArrayDataTypeFloat32 error:nil];
        MLMultiArray *wrongType = [[MLMultiArray alloc] initWithShape:@[@1] dataType:MLMultiArrayDataTypeInt32 error:nil];
        MLMultiArray *wrongRank = [[MLMultiArray alloc] initWithShape:@[@1,@1,@1,@1,@1,@1,@1,@1,@1] dataType:MLMultiArrayDataTypeFloat32 error:nil];
        assert(good && wrongType && wrongRank);
        float untouched = 42.0f;
        char message[1024] = {0};
        assert(!copy_output(nil, &untouched, 1, message));
        assert(!copy_output(good, &untouched, 2, message));
        assert(!copy_output(wrongType, &untouched, 1, message));
        assert(!copy_output(wrongRank, &untouched, 1, message));
        assert(untouched == 42.0f && message[0]);
        puts("8 exact tensor copies; 4 invalid outputs rejected; bounded property access");
    }
    return 0;
}
