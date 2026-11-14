import AppKit
let size = NSSize(width:1024,height:1024)
let image = NSImage(size:size)
image.lockFocus()
NSColor(calibratedRed:0.08,green:0.14,blue:0.18,alpha:1).setFill()
NSBezierPath(roundedRect:NSRect(x:24,y:24,width:976,height:976),xRadius:210,yRadius:210).fill()
NSColor(calibratedRed:0.39,green:0.78,blue:0.68,alpha:1).setFill()
for y in [300,460,620] { NSBezierPath(roundedRect:NSRect(x:220,y:y,width:584,height:110),xRadius:30,yRadius:30).fill() }
NSColor(calibratedRed:0.08,green:0.14,blue:0.18,alpha:1).setFill()
for y in [335,495,655] { NSBezierPath(ovalIn:NSRect(x:265,y:y,width:40,height:40)).fill() }
image.unlockFocus()
let rep=NSBitmapImageRep(data:image.tiffRepresentation!)!
guard CommandLine.arguments.count == 2 else { fatalError("Usage: icon.swift /absolute/output.png") }
try rep.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:CommandLine.arguments[1]))
