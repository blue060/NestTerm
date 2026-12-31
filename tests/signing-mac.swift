// A disposable client. The production UI and real server entries are never opened.
import Foundation
import Security
#if SECOND
print("Build B")
#else
print("Build A")
#endif
let args = CommandLine.arguments
let tool = Process()
tool.executableURL = URL(fileURLWithPath: args[1])
tool.arguments = [args[2], "dev.termnest.client", args[3]]
let input = Pipe(), output = Pipe()
tool.standardInput = input
tool.standardOutput = output
try tool.run()
let value = Data("isolated-fixture-测试".utf8)
if args[2]=="set" {input.fileHandleForWriting.write(value)}
input.fileHandleForWriting.closeFile()
let result = output.fileHandleForReading.readDataToEndOfFile()
tool.waitUntilExit()
guard tool.terminationStatus == 0 else {exit(tool.terminationStatus)}
if args[2]=="get" && result != value {exit(2)}
