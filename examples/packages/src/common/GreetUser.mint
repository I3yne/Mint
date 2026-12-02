--!strict
className GreetUser
package {
    Greeter,
    Promise,
}

func Greet(name: string): string
    return Greeter.hello(name)
end

func WrappedGreeting(name: string): any
    return Promise.resolved(Greeter.hello(name))
end
