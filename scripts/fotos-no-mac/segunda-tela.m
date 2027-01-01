// Liga uma segunda tela de mentira em um Mac de teste, enquanto este programa estiver aberto.
// Usa classes internas do macOS: só para máquinas descartáveis.
#import <Cocoa/Cocoa.h>

@interface NSObject (TelaDeMentira)
- (instancetype)initWithDescriptor:(id)descriptor;
- (instancetype)initWithWidth:(unsigned)w height:(unsigned)h refreshRate:(double)r;
- (BOOL)applySettings:(id)settings;
@end

int main(void) {
  @autoreleasepool {
    Class Desc = NSClassFromString(@"CGVirtualDisplayDescriptor"), Mode = NSClassFromString(@"CGVirtualDisplayMode");
    Class Settings = NSClassFromString(@"CGVirtualDisplaySettings"), Display = NSClassFromString(@"CGVirtualDisplay");
    if (!Desc || !Mode || !Settings || !Display) { puts("sem suporte a tela virtual"); return 1; }
    id d = [Desc new];
    [d setValue:dispatch_get_main_queue() forKey:@"queue"];
    [d setValue:@"Segunda tela" forKey:@"name"];
    [d setValue:@1920 forKey:@"maxPixelsWide"];
    [d setValue:@1080 forKey:@"maxPixelsHigh"];
    [d setValue:[NSValue valueWithSize:NSMakeSize(530, 300)] forKey:@"sizeInMillimeters"];
    [d setValue:@0x1234 forKey:@"productID"];
    [d setValue:@0x3456 forKey:@"vendorID"];
    [d setValue:@1 forKey:@"serialNum"];
    id display = [[Display alloc] initWithDescriptor:d];
    id s = [Settings new];
    [s setValue:@0 forKey:@"hiDPI"];
    [s setValue:@[ [[Mode alloc] initWithWidth:1920 height:1080 refreshRate:60] ] forKey:@"modes"];
    BOOL ok = [display applySettings:s];
    printf("tela %s\n", ok ? "ligada" : "recusada"); fflush(stdout);
    if (!ok) return 1;
    [[NSRunLoop mainRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:240]];
    (void)display;
  }
  return 0;
}
