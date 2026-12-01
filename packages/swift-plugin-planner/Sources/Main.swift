import Foundation
import Basics

@main
struct Main {
    static func main() async {
        do {
            guard CommandLine.arguments.count == 2 else { throw PlannerError("expected one selected-input JSON file") }
            let data = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]))
            let decoder = JSONDecoder()
            decoder.keyDecodingStrategy = .convertFromSnakeCase
            let request = try decoder.decode(PlannerRequest.self, from: data)
            try request.validate()
            try request.configureEnvironment()
            let observability = ObservabilitySystem { _, diagnostic in
                FileHandle.standardError.write(Data("\(diagnostic)\n".utf8))
            }
            let result = try await planPlugin(request, scope: observability.topScope)
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.sortedKeys]
            encoder.keyEncodingStrategy = .convertToSnakeCase
            FileHandle.standardOutput.write(try encoder.encode(result))
            FileHandle.standardOutput.write(Data("\n".utf8))
        } catch {
            FileHandle.standardError.write(Data("struo-plugin-plan: \(error)\n".utf8))
            exit(1)
        }
    }
}
