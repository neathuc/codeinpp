/// Returns a concise, beginner-friendly English hint for common GCC/Clang C/C++ errors.
/// Always preserves the original compiler diagnostic separately.
pub fn beginner_hint_for_message(message: &str) -> Option<&'static str> {
    let lower = message.to_ascii_lowercase();

    if lower.contains("expected ';'") || lower.contains("expected ‘;’") {
        return Some(
            "Check the end of this line or the line right above it for a missing semicolon (;).",
        );
    }
    if lower.contains("expected ',' or ';'") {
        return Some(
            "You may be missing a semicolon (;) or comma (,) right before this token.",
        );
    }
    if lower.contains("expected '}'") || lower.contains("expected ‘}’") || lower.contains("expected declaration at end of input") {
        return Some(
            "A closing curly brace (}) appears to be missing earlier in this block or function.",
        );
    }
    if lower.contains("expected ')'") || lower.contains("expected ‘)’") {
        return Some(
            "A closing parenthesis ')' is missing in this expression or function call.",
        );
    }
    if lower.contains("was not declared in this scope")
        || lower.contains("use of undeclared identifier")
        || lower.contains("undeclared (first use")
    {
        return Some(
            "Check for a typo, declare the variable/function before using it, or include its header (e.g. #include <iostream> or std:: prefix).",
        );
    }
    if lower.contains("no such file or directory") {
        return Some(
            "The #include header path could not be found. Verify the filename spelling and quotes (\"local.h\" vs <system.h>).",
        );
    }
    if lower.contains("undefined reference to") {
        return Some(
            "Linker error: this function or variable was declared, but its implementation or library flag (e.g. -lm, -pthread) was not linked.",
        );
    }
    if lower.contains("multiple definition of") {
        return Some(
            "Linker error: this symbol is defined in more than one file. Keep non-inline function bodies in .c/.cpp files and use header guards (#pragma once).",
        );
    }
    if lower.contains("cannot find -l") {
        return Some(
            "The requested library flag (-l...) is not installed or its development package (-devel / -dev) is missing.",
        );
    }
    if lower.contains("unused variable") {
        return Some(
            "This variable is declared but never read. Remove it if unneeded, or use it in your logic.",
        );
    }
    if lower.contains("unused parameter") {
        return Some(
            "This function parameter is never used inside the function body.",
        );
    }
    if lower.contains("control reaches end of non-void function")
        || lower.contains("non-void function does not return a value")
    {
        return Some(
            "Make sure every execution path in this function ends with a `return` statement.",
        );
    }
    if lower.contains("suggest parentheses around assignment used as truth value")
        || lower.contains("using the result of an assignment as a condition")
    {
        return Some(
            "Did you mean `==` (comparison) instead of `=` (assignment) inside the `if`/`while` condition?",
        );
    }
    if lower.contains("invalid conversion from")
        || lower.contains("cannot convert")
        || lower.contains("incompatible pointer type")
    {
        return Some(
            "Type mismatch: the value's type does not match what is expected. Check variable types, pointers, or `const` qualifiers.",
        );
    }
    if lower.contains("redefinition of") || lower.contains("redeclaration of") {
        return Some(
            "This name was already defined in the same scope. Rename it or remove the duplicate declaration.",
        );
    }
    if lower.contains("no matching function for call")
        || lower.contains("too few arguments")
        || lower.contains("too many arguments")
    {
        return Some(
            "The number or types of arguments passed do not match any overload of this function.",
        );
    }
    if lower.contains("division by zero") {
        return Some(
            "Avoid dividing or taking modulo by zero, which causes undefined behavior at runtime.",
        );
    }
    if lower.contains("format '%") || lower.contains("format specifies type") {
        return Some(
            "A printf/scanf format specifier (like %d, %f, %s) does not match the argument type.",
        );
    }
    if lower.contains("comparison of integer expressions of different signedness")
        || lower.contains("comparison of integers of different signs")
    {
        return Some(
            "You are comparing a signed `int` with an unsigned type like `size_t` (e.g. `.size()`). Use `size_t` for the loop counter or cast carefully.",
        );
    }
    if lower.contains("is used uninitialized") || lower.contains("may be used uninitialized") {
        return Some(
            "Assign an initial value to this variable (e.g. `int x = 0;`) before reading it.",
        );
    }
    if lower.contains("cannot bind non-const lvalue reference") {
        return Some(
            "A temporary value cannot bind to a non-const reference (`T&`). Try changing the parameter to `const T&` or passing a variable.",
        );
    }
    if lower.contains("expected primary-expression") || lower.contains("expected expression") {
        return Some(
            "Syntax error in an expression: check for stray operators, missing operands, or unmatched brackets.",
        );
    }
    if lower.contains("does not name a type") || lower.contains("unknown type name") {
        return Some(
            "The compiler does not recognize this type name. Check spelling, `std::` namespace, or missing `#include`.",
        );
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provides_clear_english_hints_for_classic_errors() {
        assert!(beginner_hint_for_message("expected ';' before 'return'")
            .expect("semicolon hint")
            .contains("semicolon"));
        assert!(beginner_hint_for_message("'cout' was not declared in this scope")
            .expect("undeclared hint")
            .contains("#include"));
        assert!(beginner_hint_for_message("undefined reference to `sqrt'")
            .expect("linker hint")
            .contains("Linker error"));
        assert!(beginner_hint_for_message("missing.h: No such file or directory")
            .expect("header hint")
            .contains("#include"));
        assert!(
            beginner_hint_for_message("suggest parentheses around assignment used as truth value")
                .expect("assignment hint")
                .contains("==")
        );
    }

    #[test]
    fn returns_none_for_unrecognized_diagnostic() {
        assert_eq!(
            beginner_hint_for_message("completely bespoke internal compiler remark"),
            None
        );
    }
}
