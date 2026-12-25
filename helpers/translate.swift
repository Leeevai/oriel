// Translates text with what macOS has for it. Nothing leaves the computer.
//
// Oriel starts this program when something is to be translated and ends it when
// that is over, because only Swift can ask macOS for a translation. It reads one
// question per line and answers each with one line, both in JSON:
//
//     {"text": "Guten Morgen", "to": "en", "second": "es"}
//     {"from": "de", "text": "Good morning", "to": "en"}
//
// Without "from", it finds out which language the text is in. If that is the one
// to translate into, "second" is used. When something is wrong, there is a
// "problem" instead of the text. A question without a text asks for the languages.

import Foundation
import NaturalLanguage
import Translation

struct Question: Decodable {
    var text: String?
    var from: String?
    var to: String?
    var second: String?
}

struct Answer: Encodable {
    var text: String?
    var from: String?
    var to: String?
    /// "old", "unknown", "missing", "unsupported" or "failed".
    var problem: String?
    var languages: [String]?
}

// The tools for older systems do not know what this needs. They leave it out.
#if compiler(>=6.2)
@available(macOS 26.0, *)
final class Translator {
    private let availability = LanguageAvailability()
    /// Those that were used before are ready sooner.
    private var sessions: [String: TranslationSession] = [:]
    /// The languages that macOS translates.
    private var known: [Locale.Language] = []

    /// How common texts in some languages are, roughly. Without this, "cat" is
    /// taken for Catalan and "water" for Dutch.
    private let common: [NLLanguage: Double] = [
        .english: 0.25, .spanish: 0.12, .french: 0.12, .german: 0.12, .portuguese: 0.07,
        .italian: 0.07, .dutch: 0.04, .polish: 0.04, .turkish: 0.03, .swedish: 0.02,
    ]

    func languages() async -> Answer {
        let languages = await supported()
        return Answer(languages: Set(languages.map(\.minimalIdentifier)).sorted())
    }

    private func supported() async -> [Locale.Language] {
        if known.isEmpty {
            known = await availability.supportedLanguages
        }
        return known
    }

    func answer(_ text: String, _ question: Question) async -> Answer {
        var found = question.from
        if found == nil {
            found = await language(of: text)
        }
        guard let from = found else {
            return Answer(problem: "unknown")
        }
        var to = question.to ?? "en"
        if same(from, to), let second = question.second {
            to = second
        }
        var answer = Answer(from: from, to: to)
        if same(from, to) {
            answer.text = text
            return answer
        }
        let (source, target) = (Locale.Language(identifier: from), Locale.Language(identifier: to))
        switch await availability.status(from: source, to: target) {
        case .installed: break
        case .supported:
            answer.problem = "missing"
            return answer
        default:
            answer.problem = "unsupported"
            return answer
        }
        let pair = "\(from) \(to)"
        let session = sessions[pair] ?? TranslationSession(installedSource: source, target: target)
        sessions[pair] = session
        do {
            answer.text = try await session.translate(text).targetText
        } catch {
            sessions[pair] = nil
            answer.problem = "failed"
        }
        return answer
    }

    private func same(_ one: String, _ other: String) -> Bool {
        let (one, other) = (Locale.Language(identifier: one), Locale.Language(identifier: other))
        return one.languageCode == other.languageCode && one.script == other.script
    }

    private func language(of text: String) async -> String? {
        let recognizer = NLLanguageRecognizer()
        recognizer.processString(text)
        guard let (first, sure) = recognizer.languageHypotheses(withMaximum: 1).first else {
            return nil
        }
        // A whole sentence may well be in a language that macOS does not translate.
        if sure > 0.9 && text.count > 20 {
            return first.rawValue
        }
        // A word can be in many languages. It is most likely in one of the common.
        recognizer.reset()
        recognizer.languageConstraints = await supported().map { language in
            let code = language.languageCode?.identifier ?? ""
            let script = code == "zh" ? language.script : nil
            return NLLanguage(rawValue: script.map { "\(code)-\($0.identifier)" } ?? code)
        }
        recognizer.languageHints = common
        recognizer.processString(text)
        return (recognizer.dominantLanguage ?? first).rawValue
    }
}
#endif

@main
struct Main {
    static func main() async {
        while let line = readLine() {
            guard let question = try? JSONDecoder().decode(Question.self, from: Data(line.utf8)) else {
                continue
            }
            write(await answer(question))
        }
    }

    static func answer(_ question: Question) async -> Answer {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            guard let text = question.text else {
                return await translator.languages()
            }
            return await translator.answer(text, question)
        }
        #endif
        return Answer(problem: "old")
    }

    #if compiler(>=6.2)
    @available(macOS 26.0, *)
    static let translator = Translator()
    #endif

    static func write(_ answer: Answer) {
        guard var line = try? JSONEncoder().encode(answer) else {
            return
        }
        line.append(0x0A)
        FileHandle.standardOutput.write(line)
    }
}
