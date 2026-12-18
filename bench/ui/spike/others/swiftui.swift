//// 01_counter
struct Counter: View {
    @State private var n = 0
    var body: some View {
        VStack {
            Text("Count: \(n)")
            HStack {
                Button("+") { n += 1 }
                Button("-") { n -= 1 }.disabled(n == 0)
            }
        }
    }
}
//// 02_toggle
struct Prefs: View {
    @State private var on = false
    var body: some View {
        VStack {
            Toggle("Notifications", isOn: $on)
            Text(on ? "Notifications are on" : "Notifications are off")
        }
    }
}
//// 03_todo
struct Todo: Identifiable {
    let id = UUID()
    var text: String
    var done = false
}

struct Todos: View {
    @State private var todos: [Todo] = []
    @State private var draft = ""
    var trimmed: String { draft.trimmingCharacters(in: .whitespaces) }
    var body: some View {
        VStack {
            TextField("New todo", text: $draft)
            Button("Add") {
                todos.append(Todo(text: trimmed))
                draft = ""
            }.disabled(trimmed.isEmpty)
            List {
                ForEach($todos) { $t in
                    HStack {
                        Toggle("Done: \(t.text)", isOn: $t.done)
                        Button("Remove: \(t.text)") { todos.removeAll { $0.id == t.id } }
                    }
                }
            }
            Text("\(todos.filter { !$0.done }.count) left")
        }
    }
}
//// 04_validate
struct Signup: View {
    @State private var name = ""
    var verdict: String {
        if name.isEmpty { return "Enter a username" }
        if name.count < 3 { return "Too short" }
        if name.contains(" ") { return "No spaces" }
        return "OK"
    }
    var body: some View {
        VStack {
            TextField("Username", text: $name)
            Text(verdict)
        }
    }
}
//// 05_shared
struct Fruit: View {
    @State private var a = 0
    @State private var b = 0
    var body: some View {
        VStack {
            Stepper("Apples", value: $a, in: 0...9)
            Stepper("Pears", value: $b, in: 0...9)
            Text("Total: \(a + b)")
            Button("Reset") { a = 0; b = 0 }.disabled(a + b == 0)
        }
    }
}
//// 06_temperature
struct Temp: View {
    @State private var c = "0"
    @State private var f = "32"
    var body: some View {
        VStack {
            TextField("Celsius", text: Binding(
                get: { c },
                set: { c = $0; if let x = Int($0) { f = String(x * 9 / 5 + 32) } }))
            TextField("Fahrenheit", text: Binding(
                get: { f },
                set: { f = $0; if let x = Int($0) { c = String((x - 32) * 5 / 9) } }))
        }
    }
}
//// 07_filter
struct Fruits: View {
    let all = ["Apple", "Banana", "Cherry", "Grape", "Mango"]
    @State private var q = ""
    var shown: [String] { q.isEmpty ? all : all.filter { $0.localizedCaseInsensitiveContains(q) } }
    var body: some View {
        VStack {
            TextField("Filter", text: $q)
            Text("\(shown.count) shown")
            List(shown, id: \.self) { Text($0) }
        }
    }
}
//// 08_form
struct SignupForm: View {
    @State private var name = ""
    @State private var email = ""
    @State private var msg = ""
    var body: some View {
        VStack {
            TextField("Name", text: $name)
            TextField("Email", text: $email)
            Button("Submit") {
                let n = name.trimmingCharacters(in: .whitespaces)
                if n.isEmpty {
                    msg = "Name required"
                } else if !email.contains("@") {
                    msg = "Invalid email"
                } else {
                    msg = "Thanks, \(n)"
                    name = ""
                    email = ""
                }
            }
            if !msg.isEmpty { Text(msg) }
        }
    }
}
//// 09_navigation
struct Contacts: View {
    var body: some View {
        NavigationStack {
            VStack {
                Text("Contacts")
                ForEach(["Ada", "Grace", "Linus"], id: \.self) { n in
                    NavigationLink(n, value: n)
                }
            }
            .navigationDestination(for: String.self) { n in
                VStack {
                    Image(systemName: "person.circle").accessibilityLabel("Avatar")
                    Text("Name: \(n)")
                }
                .navigationTitle("Contacts")
            }
        }
    }
}
//// 10_fetch
enum Load {
    case loading, ready(String), failed(String)
}

struct Greeting: View {
    @State private var state = Load.loading
    var body: some View {
        VStack {
            switch state {
            case .loading:
                Text("Loading...")
            case .ready(let s):
                Text("Hello: \(s)")
            case .failed(let e):
                Text("Failed: \(e)")
                Button("Retry") {
                    state = .loading
                    Task { await load() }
                }
            }
        }
        .task { await load() }
    }

    func load() async {
        do {
            let (data, _) = try await URLSession.shared.data(from: URL(string: "/greeting")!)
            state = .ready(String(decoding: data, as: UTF8.self))
        } catch {
            state = .failed(error.localizedDescription)
        }
    }
}
//// 11_stopwatch
struct Watch: View {
    @State private var ms = 0
    @State private var running = false
    let timer = Timer.publish(every: 0.1, on: .main, in: .common).autoconnect()
    var body: some View {
        VStack {
            Text("\(ms / 1000).\(ms % 1000 / 100) s")
            Button(running ? "Stop" : "Start") { running.toggle() }
            Button("Reset") {
                ms = 0
                running = false
            }
        }
        .onReceive(timer) { _ in if running { ms += 100 } }
    }
}
//// 12_tictactoe
struct Game: View {
    @State private var board = Array(repeating: "", count: 9)
    @State private var turn = "X"
    var winner: String {
        let lines = [[0, 1, 2], [3, 4, 5], [6, 7, 8], [0, 3, 6], [1, 4, 7], [2, 5, 8], [0, 4, 8], [2, 4, 6]]
        for l in lines where board[l[0]] != "" && board[l[0]] == board[l[1]] && board[l[1]] == board[l[2]] {
            return board[l[0]]
        }
        return ""
    }
    var status: String {
        if winner != "" { return "Winner: \(winner)" }
        return board.contains("") ? "Turn: \(turn)" : "Draw"
    }
    var body: some View {
        VStack {
            Text(status)
            ForEach(0..<3) { r in
                Text((0..<3).map { board[r * 3 + $0].isEmpty ? "." : board[r * 3 + $0] }.joined(separator: "|"))
            }
            ForEach(0..<9) { i in
                Button("cell \(i + 1)") {
                    board[i] = turn
                    turn = turn == "X" ? "O" : "X"
                }
                .disabled(board[i] != "" || winner != "")
            }
            Button("New game") {
                board = Array(repeating: "", count: 9)
                turn = "X"
            }
        }
    }
}
